"""Visual diagnostics for Monte Carlo pricing uncertainty and exercise decisions.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.models.monte_carlo import EuropeanPricer
>>> from finstack_quant import reporting
>>> call = dict(spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call")
>>> grid = {"type": "times", "times": [0.0, 1.0]}
>>> marks = [EuropeanPricer(n, 7, False, False).price_gbm(call, grid, currency="USD").estimate for n in [128, 512]]
>>> ax = Figure().subplots()
>>> reporting.McConvergence(marks).plot(ax=ax) is ax
True
"""

from __future__ import annotations

from math import isfinite, nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _MUTED, _axes, _integer_ticks, _intervals, _legend, _log_axis

if TYPE_CHECKING:
    from collections.abc import Mapping

    from matplotlib.axes import Axes

    from finstack_quant.models.monte_carlo import LsmcResult
    from finstack_quant.reporting import EstimateProfile, McConvergence


class LsmcResultPlots(_ObjectPlots):
    """Charts of a ``LsmcResult``, reached as ``result.plot``.

    ``result.plot()`` shows the fitted exercise boundary.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import LsmcPricer
    >>> pricer = LsmcPricer({
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 8},
    ...     "exercise_at_start": True,
    ...     "training_paths": 128,
    ...     "num_paths": 128,
    ...     "currency": "USD",
    ... })
    >>> put = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="put"
    ... )
    >>> ax = pricer.price_american(put).plot(ax=Figure().subplots())
    >>> len(ax.lines[0].get_xdata())
    7
    """

    __slots__ = ()
    _obj: LsmcResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Plot the training sample's fitted Longstaff-Schwartz exercise boundary.

        Each reported interior exercise date contributes its strike-adjacent crossing,
        in underlying spot units.

        Parameters
        ----------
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
        """
        result = self._obj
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


class McConvergencePlots(_ObjectPlots):
    """Compare native Monte Carlo price estimates across simulation budgets.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant import reporting
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> marks = [EuropeanPricer(n, 7, False, False).price_gbm(call, grid, currency="USD").estimate for n in [128, 512]]
    >>> ax = reporting.McConvergence(marks).plot(ax=Figure().subplots())
    >>> list(ax.lines[0].get_xdata()) == [128, 512]
    True
    """

    __slots__ = ()
    _obj: McConvergence

    def __call__(
        self, *, reference: float | None = None, intervals: bool = True, logx: bool = False, ax: Axes | None = None
    ) -> Axes:
        """Compare native Monte Carlo price estimates across simulation budgets.

        Parameters
        ----------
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
        >>> from finstack_quant import reporting
        >>> call = dict(
        ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> marks = [
        ...     EuropeanPricer(n, 7, False, False).price_gbm(call, grid, currency="USD").estimate for n in [128, 512]
        ... ]
        >>> ax = reporting.McConvergence(marks).plot(ax=Figure().subplots())
        >>> list(ax.lines[0].get_xdata()) == [128, 512]
        True
        """
        estimates = self._obj.estimates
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


class EstimateProfilePlots(_ObjectPlots):
    """Draw Monte Carlo estimates with their 95% confidence intervals against one input level.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant import reporting
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> def call(spot):
    ...     return dict(
    ...         spot=spot, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ...     )
    >>> marks = {
    ...     s: EuropeanPricer(512, 7, False, False).price_gbm(call(s), grid, currency="USD").estimate
    ...     for s in (90.0, 110.0)
    ... }
    >>> ax = reporting.EstimateProfile(marks).plot(xlabel="Spot", label="Call", ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Price (USD)'
    """

    __slots__ = ()
    _obj: EstimateProfile

    def __call__(
        self,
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
        >>> from finstack_quant import reporting
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> def call(spot):
        ...     return dict(
        ...         spot=spot,
        ...         strike=100,
        ...         rate=0.05,
        ...         dividend_yield=0,
        ...         volatility=0.2,
        ...         time_to_expiry=1,
        ...         option_type="call",
        ...     )
        >>> marks = {
        ...     s: EuropeanPricer(512, 7, False, False).price_gbm(call(s), grid, currency="USD").estimate
        ...     for s in (90.0, 110.0)
        ... }
        >>> ax = reporting.EstimateProfile(marks).plot(xlabel="Spot", label="Call", ax=Figure().subplots())
        >>> ax.get_ylabel()
        'Price (USD)'
        """
        estimates = self._obj.results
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
