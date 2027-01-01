"""Charts of simulated and captured model paths: trajectories, states, events and outcomes.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.models.monte_carlo import EuropeanPricer
>>> call = dict(spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call")
>>> grid = {"type": "times", "times": [0.0, 0.25, 1.0]}
>>> paths = (
...     EuropeanPricer(32, 7, False, False).price_gbm(call, grid, capture={"mode": "all"}, currency="USD").capture.paths
... )
>>> left, right = Figure().subplots(1, 2)
>>> _ = paths.plot.state_distribution(ax=left)
>>> _ = paths.plot.payoffs(ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _COBALT, _INK, _MUTED, _axes, _format_path, _legend, _money_axis, _percent, _scale

if TYPE_CHECKING:
    from collections.abc import Sequence

    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt
    import pandas as pd

    from finstack_quant.models.capture import PathDataset
    from finstack_quant.models.credit import SimulatedPaths
    from finstack_quant.models.monte_carlo import PathSummary

    # Original path ID, observation times in years and one row of states per time.
    _Path = tuple[str, npt.NDArray[np.float64], npt.NDArray[np.float64]]


class PathDatasetPlots(_ObjectPlots):
    """Charts of a ``PathDataset``, reached as ``paths.plot``.

    ``paths.plot()`` traces one state variable along each captured path. The other
    charts compare states across paths, locate pricing events and show what each
    path paid. Every chart except ``paths.plot.payoff_distribution()`` needs a
    capture with states enabled.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 0.25, 1.0]}
    >>> paths = (
    ...     EuropeanPricer(32, 7, False, False)
    ...     .price_gbm(call, grid, capture={"mode": "all"}, currency="USD")
    ...     .capture.paths
    ... )
    >>> len(paths.plot(count=4, ax=Figure().subplots()).lines)
    4
    """

    __slots__ = ()
    _obj: PathDataset

    def __call__(
        self,
        *,
        factor: str | None = None,
        count: int = 20,
        grid: Literal["observed", "simulation"] = "observed",
        color: str | None = None,
        alpha: float = 0.7,
        ax: Axes | None = None,
    ) -> Axes:
        """Trace individual captured trajectories of one named state variable.

        Each trajectory stops at its own last observation.

        Parameters
        ----------
        factor : str or None
            Exact name from the capture's factor descriptors. Omit for the first
            state variable.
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
            keep the paths in the background of overlays such as
            ``paths.plot.events()``. Omit to cycle the theme colors path by path.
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
            If count is nonpositive, the factor or grid is unavailable, the
            capture has no states, or the native export exceeds its budget.
        TypeError
            If count is not an integer.
        ImportError
            If Matplotlib is unavailable.
        """
        if grid not in {"observed", "simulation"}:
            raise ValueError("Choose observed or simulation.")
        names, rows, sample = _capture_rows(self._obj, count, simulation=grid == "simulation")
        return _trajectories(names, rows, sample, factor, color, alpha, ax)

    def terminal_distribution(self, *, factor: str | None = None, bins: int = 30, ax: Axes | None = None) -> Axes:
        """Plot the last observed value of one state variable for each retained path.

        Early termination can give different final observation times across paths.

        Parameters
        ----------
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
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> call = dict(
        ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> paths = (
        ...     EuropeanPricer(32, 7, False, False)
        ...     .price_gbm(call, grid, capture={"mode": "all"}, currency="USD")
        ...     .capture.paths
        ... )
        >>> len(paths.plot.terminal_distribution(bins=5, ax=Figure().subplots()).patches)
        5
        """
        paths = self._obj
        _positive_bins(bins)
        values = paths.terminal_values(factor)
        name = factor if factor is not None else paths.factors[0]["name"]
        return _terminal(values, name, f"Last observed state · {len(values):,} retained paths", bins, ax)

    def state_distribution(
        self,
        *,
        factor: str | None = None,
        times: Sequence[float] | None = None,
        percent: bool = False,
        ax: Axes | None = None,
    ) -> Axes:
        """Compare cross-sectional model states at selected observation times.

        Each box includes only physical paths observed at that exact time. Earlier
        stops are excluded from later boxes, so the sample can change.

        Parameters
        ----------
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
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> call = dict(
        ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
        ... )
        >>> grid = {"type": "times", "times": [0.0, 0.25, 1.0]}
        >>> paths = (
        ...     EuropeanPricer(32, 7, False, False)
        ...     .price_gbm(call, grid, capture={"mode": "all"}, currency="USD")
        ...     .capture.paths
        ... )
        >>> len(paths.plot.state_distribution(times=[0.25, 1.0], ax=Figure().subplots()).patches)
        2
        """
        names, points = _capture_points(self._obj)
        name = names[0] if factor is None else names[names.index(factor)]
        samples = points.groupby("time", sort=True)[name]
        selected = _knots(sorted(set(points["time"])), times)
        return _state_boxes(name, selected, [samples.get_group(time).to_numpy() for time in selected], percent, ax)

    def state_phase(self, x: str, y: str, *, count: int = 4, ax: Axes | None = None) -> Axes:
        """Trace the joint evolution of two state variables along each captured path.

        Each line uses the economic observations through its path's stopping time.

        Parameters
        ----------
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
        >>> from finstack_quant.models import HestonParams, OptionContractParams
        >>> from finstack_quant.models.monte_carlo import price_heston
        >>> contract = OptionContractParams(
        ...     spot=100, strike=100, rate=0.05, dividend_yield=0, time_to_expiry=1, option_type="put"
        ... )
        >>> heston = HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7)
        >>> grid = {"type": "uniform", "expiry": 1.0, "num_steps": 12}
        >>> result = price_heston(
        ...     contract,
        ...     heston,
        ...     {
        ...         "time_grid": grid,
        ...         "num_paths": 12,
        ...         "seed": "7",
        ...         "currency": "USD",
        ...         "antithetic": False,
        ...         "use_parallel": False,
        ...         "capture": {"mode": "all"},
        ...     },
        ... )
        >>> len(result.capture.paths.plot.state_phase("spot", "variance", ax=Figure().subplots()).lines)
        4
        """
        if x == y:
            raise ValueError("Choose two distinct state variables.")
        return _phase(*_capture_rows(self._obj, count), x, y, ax)

    def payoffs(
        self, *, factor: str | None = None, outcome: Literal["pv", "settlement"] = "pv", ax: Axes | None = None
    ) -> Axes:
        """Compare each retained path's last state with its discounted PV or final settlement.

        Each point is one retained physical trajectory, including any antithetic
        partner.

        Parameters
        ----------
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
        >>> call = dict(
        ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> paths = (
        ...     EuropeanPricer(32, 7, False, False)
        ...     .price_gbm(call, grid, capture={"mode": "all"}, currency="USD")
        ...     .capture.paths
        ... )
        >>> ax = paths.plot.payoffs(ax=Figure().subplots())
        >>> len(ax.collections[0].get_offsets())
        32
        """
        paths = self._obj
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

    def events(self, *, factor: str | None = None, kind: str | None = None, ax: Axes | None = None) -> Axes:
        """Locate pricing decisions on the exact time and state recorded for each path.

        The capture needs both states and events enabled. Observations are linked by
        original physical ID, receiving step and exact time.

        Parameters
        ----------
        factor : str or None
            Exact name of the state to plot in model units. Defaults to the first.
        kind : str or None
            Exact event kind such as "exercise". Omit to show all recorded kinds.
            Off-grid events require their own event data and cannot be matched to
            a state at a different time.
        ax : Axes or None
            Existing panel, for example the one ``paths.plot()`` returned on the
            same observed grid. Omit for a new figure.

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
        >>> call = dict(
        ...     spot=100, strike=100, rate=0.04, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> paths = (
        ...     EuropeanPricer(32, 7, False, False)
        ...     .price_gbm(call, grid, capture={"mode": "all"}, currency="USD")
        ...     .capture.paths
        ... )
        >>> ax = paths.plot.events(ax=Figure().subplots())
        >>> sum(len(group.get_offsets()) for group in ax.collections)
        32
        """
        paths = self._obj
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

    def payoff_distribution(
        self, *, outcome: str = "pv", estimate: float | None = None, bins: int = 30, ax: Axes | None = None
    ) -> Axes:
        """Show the distribution of one per-path outcome across retained pricing paths.

        Each physical path gets one observation, including both antithetic legs.
        Sampling and early termination follow the native capture.

        Parameters
        ----------
        outcome : str
            Column of ``paths.outcomes_table()`` to plot, such as ``"pv"`` (the
            default) or a product-specific amount like ``"draw_spread_attribution"``.
            Amounts are in ``paths.currency``; the axis reads in millions or
            billions from one million.
        estimate : float or None
            The run's reported estimate for this outcome, such as
            ``result.draw_spread_attribution.amount``, drawn as a dashed line. Omit to
            draw the retained-path median the capture records for ``"pv"``, or
            no line for another outcome.
        bins : int
            Positive number of equal-width histogram bins. Defaults to 30.
        ax : Axes or None
            Existing axes or None to create a figure.

        Returns:
        -------
        Axes
            Physical counts by outcome amount in the reported currency and
            pricing basis, with the estimate or the retained PV median.

        Raises:
        ------
        ValueError
            If bins is nonpositive, the capture has no exportable path outcomes,
            or ``outcome`` is not one of its outcome columns or is missing on a
            retained path.
        TypeError
            If bins is not an integer.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> market = dict(
        ...     spot=100,
        ...     strike=100,
        ...     volatility=0.2,
        ...     rate=0.05,
        ...     dividend_yield=0.0,
        ...     time_to_expiry=1.0,
        ...     option_type="put",
        ... )
        >>> grid = dict(type="uniform", expiry=1.0, num_steps=8)
        >>> result = EuropeanPricer(20, 42, False, False).price_gbm(
        ...     market, grid, capture={"mode": "all"}, currency="USD"
        ... )
        >>> ax = result.capture.paths.plot.payoff_distribution(bins=5, ax=Figure().subplots())
        >>> len(ax.patches)
        5
        """
        paths = self._obj
        _positive_bins(bins)
        columns = paths.outcomes_table().to_dict()
        if outcome not in columns:
            raise ValueError(f"Choose an outcome column among {sorted(columns)}")
        values = columns[outcome]
        if not values:
            raise ValueError("The capture contains no retained outcomes.")
        if any(value is None for value in values):
            raise ValueError(f"The capture does not record {outcome!r} on every retained path.")
        basis = f" · {paths.basis.replace('_', ' ')}" if paths.basis else ""
        factor, suffix = _scale(values)
        name = "Present value" if outcome == "pv" else outcome.replace("_", " ").capitalize()
        ax = _axes(
            ax,
            title=f"{name} · {len(values):,} of {paths.num_paths_total:,} paths",
            xlabel=f"{name} ({paths.currency}{suffix}{basis})",
            ylabel="Physical paths",
        )
        _money_axis(ax, factor, axis="x")
        ax.hist(values, bins=bins, rwidth=0.94, alpha=0.85)
        summary = paths.distribution
        if estimate is not None:
            ax.axvline(estimate, color=_INK, linestyle="--", label="Run estimate")
            _legend(ax)
        elif outcome == "pv" and summary is not None:
            ax.axvline(summary["median"], color=_INK, linestyle="--", label="Retained median")
            _legend(ax)
        return ax

    def revolver_utilization(self, *, path_ids: Sequence[int] = (0,), ax: Axes | None = None) -> Axes:
        """Inspect sampled revolving-credit utilization on the engine's economic dates.

        The capture comes from stochastic ``RevolvingCredit`` pricing. Utilization is
        the retained decimal state on each observation date.

        Parameters
        ----------
        path_ids : sequence of int
            Distinct nonnegative physical path IDs in drawing order, default (0,).
            For sampled or streamed captures, choose IDs present in this dataset.
        ax : Axes or None
            Existing panel. Omit for a new figure.

        Returns:
        -------
        Axes
            One percentage path per selected ID, labelled with its original ID.

        Raises:
        ------
        ValueError
            If the selection is empty, repeated or invalid, a path was not retained,
            or utilization states and calendar dates are unavailable or misaligned.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import RevolvingCredit, price_instrument
        >>> process = {"mean_reverting": {"theta": 0.6, "kappa": 1.0, "sigma": 0.25, "spread_sensitivity": 0.0}}
        >>> config = {"utilization_process": process, "mc_config": {"credit_spread_process": {"constant": 0.025}}}
        >>> facility = (
        ...     RevolvingCredit
        ...     .example()
        ...     .to_builder()
        ...     .rate(0.06)
        ...     .draw_repay_spec({"stochastic": config})
        ...     .instrument_pricing_overrides({
        ...         "model_config": {"mc_paths": 4, "mc_antithetic": True, "mc_seed_scenario": "revolver_doc"}
        ...     })
        ...     .build()
        ... )
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", facility.issue_date, 0.04, "act_365f"))
        >>> extras = {"capture": {"paths": {"mode": "all"}}}
        >>> result = price_instrument(facility, market, facility.issue_date, extras=extras)
        >>> ax = result.capture.paths.plot.revolver_utilization(path_ids=[1, 0], ax=Figure().subplots())
        >>> ax.get_legend_handles_labels()[1]
        ['Path 1', 'Path 0']
        """
        import numpy as np

        paths = self._obj
        names = [factor["name"] for factor in paths.factors]
        if "utilization" not in names:
            raise ValueError("Capture revolving credit paths with the utilization factor.")
        if not path_ids or any(type(i) is not int or i < 0 for i in path_ids) or len(set(path_ids)) != len(path_ids):
            raise ValueError("Select one or more distinct nonnegative path IDs.")
        column = names.index("utilization")
        series = []
        for path_id in path_ids:
            path = paths.path(path_id)
            if path is None:
                raise ValueError(f"Path {path_id} was not retained.")
            dates = path["dates"]
            values = path["states"][column :: len(names)]
            if not dates or None in dates or len(dates) != len(values):
                raise ValueError(f"Path {path_id} needs one dated utilization observation per step.")
            series.append((path_id, np.asarray(dates, dtype="datetime64[D]"), values))
        ax = _axes(ax, title="Revolver utilization", xlabel="Observation date", ylabel="Utilization")
        for path_id, days, observations in series:
            ax.plot(days, observations, ".-", label=f"Path {path_id}")
        return _format_path(ax)


class PathSummaryPlots(_ObjectPlots):
    """Charts of a ``PathSummary``, reached as ``paths.plot``.

    ``paths.plot()`` traces one state variable along each simulated path. The other
    charts compare the states across paths, at the horizon or at selected times,
    and trace two states together.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> paths = simulate_paths({
    ...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
    ...     "scheme": "exact",
    ...     "use_parallel": False,
    ...     "antithetic": False,
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "times", "times": [0.0, 0.25, 1.0]},
    ...     "num_paths": 20,
    ...     "seed": "7",
    ... })
    >>> len(paths.plot(count=4, ax=Figure().subplots()).lines)
    4
    """

    __slots__ = ()
    _obj: PathSummary

    def __call__(
        self,
        *,
        factor: str | None = None,
        count: int = 20,
        color: str | None = None,
        alpha: float = 0.7,
        ax: Axes | None = None,
    ) -> Axes:
        """Trace individual Monte Carlo trajectories of one named state variable.

        Parameters
        ----------
        factor : str or None
            Exact name from factor_names. Omit for the first state variable.
            Coordinates stay in their original units, including decimal rates.
        count : int
            Positive maximum number of physical paths to show in original ID order.
            Defaults to 20. The native export materializes every path.
        color : str or None
            One Matplotlib color for every path, such as "0.45" for grey, to
            keep the paths in the background of overlays. Omit to cycle the theme
            colors path by path.
        alpha : float
            Line opacity in [0, 1]. Defaults to 0.7; lower values, such as 0.35,
            let overlaid markers stand out.
        ax : Axes or None
            Existing axes. Omit for a new figure.

        Returns:
        -------
        Axes
            One line per path against elapsed model years. Use line.get_gid()
            to read the physical path ID as a string.

        Raises:
        ------
        ValueError
            If count is nonpositive, the factor is unavailable, or the native
            export has inconsistent dimensions or exceeds its budget.
        TypeError
            If count is not an integer.
        ImportError
            If Matplotlib is unavailable.
        """
        names, rows, sample = _summary_rows(self._obj, count)
        return _trajectories(names, rows, sample, factor, color, alpha, ax)

    def terminal_distribution(self, *, factor: str | None = None, bins: int = 30, ax: Axes | None = None) -> Axes:
        """Plot the simulated value of one state variable at the horizon.

        Parameters
        ----------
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
        >>> paths = simulate_paths({
        ...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
        ...     "scheme": "exact",
        ...     "use_parallel": False,
        ...     "antithetic": False,
        ...     "initial_state": [100.0],
        ...     "time_grid": {"type": "times", "times": [0.0, 1.0]},
        ...     "num_paths": 20,
        ...     "seed": "7",
        ... })
        >>> len(paths.plot.terminal_distribution(bins=5, ax=Figure().subplots()).patches)
        5
        """
        paths = self._obj
        _positive_bins(bins)
        values = paths.terminal_values(factor)
        name = factor if factor is not None else paths.factor_names[0]
        return _terminal(values, name, f"Terminal state · {paths.times[-1]:g}y", bins, ax)

    def state_distribution(
        self,
        *,
        factor: str | None = None,
        times: Sequence[float] | None = None,
        percent: bool = False,
        ax: Axes | None = None,
    ) -> Axes:
        """Compare cross-sectional model states at selected simulation times.

        Every box includes all simulated paths.

        Parameters
        ----------
        factor : str or None
            Exact state name in native units. Defaults to the first factor.
        times : sequence of float or None
            Distinct simulated model times in years, in display order. Omit to
            select up to six evenly spaced indices from the time grid.
            No time interpolation is performed.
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
            If the selection is empty, repeated or unknown, or if the states
            exceed the native export budget.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.models.monte_carlo import simulate_paths
        >>> paths = simulate_paths({
        ...     "process": {"type": "gbm", "r": 0.04, "q": 0.0, "sigma": 0.2},
        ...     "scheme": "exact",
        ...     "use_parallel": False,
        ...     "antithetic": False,
        ...     "initial_state": [100.0],
        ...     "time_grid": {"type": "times", "times": [0.0, 0.25, 1.0]},
        ...     "num_paths": 50,
        ...     "seed": "7",
        ... })
        >>> len(paths.plot.state_distribution(times=[0.25, 1.0], ax=Figure().subplots()).patches)
        2
        """
        paths = self._obj
        index = 0 if factor is None else paths.factor_names.index(factor)
        observed = paths.times
        selected = _knots(observed, times)
        states = paths.to_numpy()
        columns = [states[:, observed.index(time), index] for time in selected]
        return _state_boxes(paths.factor_names[index], selected, columns, percent, ax)

    def state_phase(self, x: str, y: str, *, count: int = 4, ax: Axes | None = None) -> Axes:
        """Trace the joint evolution of two state variables along each simulated path.

        Parameters
        ----------
        x : str
            Exact horizontal factor name, for example "spot" for Heston.
        y : str
            Exact vertical factor name, for example "variance" for Heston.
            Both coordinates retain the model's units.
        count : int
            Maximum number of physical paths in original ID order. Defaults to four.
            The native export materializes all simulated states.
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
            or the states exceed the native export budget.
        TypeError
            If count is not an integer.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.models.monte_carlo import simulate_paths
        >>> process = dict(type="heston", r=0.03, q=0.0, kappa=1.5, theta=0.04, vol_of_vol=0.2, rho=-0.6, v0=0.04)
        >>> grid = {"type": "uniform", "expiry": 1.0, "num_steps": 12}
        >>> spec = {
        ...     "process": process,
        ...     "scheme": "qe_m",
        ...     "antithetic": False,
        ...     "use_parallel": False,
        ...     "initial_state": [100.0],
        ...     "num_paths": 12,
        ...     "seed": "7",
        ...     "time_grid": grid,
        ... }
        >>> ax = simulate_paths(spec).plot.state_phase("spot", "variance", ax=Figure().subplots())
        >>> len(ax.lines)
        4
        """
        if x == y:
            raise ValueError("Choose two distinct state variables.")
        return _phase(*_summary_rows(self._obj, count), x, y, ax)


class SimulatedPathsPlots(_ObjectPlots):
    """Charts of a ``SimulatedPaths``, reached as ``paths.plot``.

    ``paths.plot()`` traces the simulated asset value of a ``MertonModel``.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
    >>> assets = MertonModel(
    ...     100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ... ).simulate_paths(4, 10, 1.0, seed=42, stream=0, antithetic=False)
    >>> assets.plot(ax=Figure().subplots()).get_ylabel()
    'Asset value'
    """

    __slots__ = ()
    _obj: SimulatedPaths

    def __call__(
        self, *, count: int = 20, color: str | None = None, alpha: float = 0.7, ax: Axes | None = None
    ) -> Axes:
        """Trace individual simulated asset-value paths against time.

        Parameters
        ----------
        count : int
            Positive maximum number of paths to show in original order. Defaults
            to 20. The native export materializes every path.
        color : str or None
            One Matplotlib color for every path, such as "0.45" for grey, to
            keep the paths in the background of overlays. Omit to cycle the theme
            colors path by path.
        alpha : float
            Line opacity in [0, 1]. Defaults to 0.7; lower values, such as 0.35,
            let overlaid markers stand out.
        ax : Axes or None
            Existing axes. Omit for a new figure.

        Returns:
        -------
        Axes
            One line per path, in the model's asset-value units, against elapsed
            years. Use line.get_gid() to read the path's index as a string.

        Raises:
        ------
        ValueError
            If count is nonpositive.
        TypeError
            If count is not an integer.
        ImportError
            If Matplotlib is unavailable.
        """
        import numpy as np

        paths = self._obj
        _positive_count(count)
        times = np.asarray(paths.times)
        # One state per path: the export is a (paths, times) matrix.
        values = np.asarray(paths.to_numpy(), dtype=np.float64)[:count]
        rows = [(str(i), times, row.reshape(-1, 1)) for i, row in enumerate(values)]
        return _trajectories(["Asset value"], rows, f"{len(rows)} of {paths.num_paths:,}", None, color, alpha, ax)


def _positive_count(count: int) -> None:
    if type(count) is not int:
        raise TypeError("count must be an integer.")
    if count < 1:
        raise ValueError("Use a positive number of paths.")


def _positive_bins(bins: int) -> None:
    if bins < 1:
        raise ValueError("Use a positive bin count.")


def _capture_points(paths: PathDataset, *, simulation: bool = False) -> tuple[list[str], pd.DataFrame]:
    """Read only actual observations, preserving early stops and the original path IDs."""
    if not paths.request["states"]:
        raise ValueError("Capture paths with states enabled.")
    factors = paths.simulation_factors if simulation else paths.factors
    points = (paths.simulation_table() if simulation else paths.points_table()).to_pandas()
    if not factors or points.empty:
        raise ValueError("No retained states on the selected grid.")
    return [f["name"] for f in factors], points


def _capture_rows(paths: PathDataset, count: int, *, simulation: bool = False) -> tuple[list[str], list[_Path], str]:
    """Select captured paths, keeping each path's own clock with its state matrix."""
    from itertools import islice

    _positive_count(count)
    names, points = _capture_points(paths, simulation=simulation)
    groups = points.groupby("path_id", sort=False)
    rows = [
        (str(path_id), frame["time"].to_numpy(), frame[names].to_numpy()) for path_id, frame in islice(groups, count)
    ]
    return names, rows, f"{len(rows)} of {len(groups):,} retained"


def _summary_rows(paths: PathSummary, count: int) -> tuple[list[str], list[_Path], str]:
    """Select simulated paths, which share one clock."""
    import numpy as np

    _positive_count(count)
    times = np.asarray(paths.times)
    rows = [(str(i), times, np.asarray(values, dtype=np.float64)) for i, values in enumerate(paths.to_numpy()[:count])]
    return paths.factor_names, rows, f"{len(rows)} of {paths.num_simulated_paths:,}"


def _trajectories(
    names: list[str],
    rows: list[_Path],
    sample: str,
    factor: str | None,
    color: str | None,
    alpha: float,
    ax: Axes | None,
) -> Axes:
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


def _terminal(values: npt.NDArray[np.float64], name: str, title: str, bins: int, ax: Axes | None) -> Axes:
    ax = _axes(ax, title=title, xlabel=name, ylabel="Physical paths")
    ax.hist(values, bins=bins, alpha=0.85, rwidth=0.94)
    return ax


def _knots(observed: list[float], times: Sequence[float] | None) -> list[float]:
    """Check the requested observation times, or space up to six over the observed grid."""
    import numpy as np

    selected = (
        [observed[i] for i in np.linspace(0, len(observed) - 1, min(6, len(observed)), dtype=int)]
        if times is None
        else list(times)
    )
    if not selected or len(selected) != len(set(selected)) or not set(selected).issubset(observed):
        raise ValueError("Select distinct observed model times in years.")
    return selected


def _state_boxes(
    name: str, times: list[float], columns: list[npt.NDArray[np.float64]], percent: bool, ax: Axes | None
) -> Axes:
    labels = [f"{time:g}y\nn={len(column):,}" for time, column in zip(times, columns, strict=True)]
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


def _phase(names: list[str], rows: list[_Path], sample: str, x: str, y: str, ax: Axes | None) -> Axes:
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
