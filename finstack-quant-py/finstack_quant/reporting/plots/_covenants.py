"""Dated covenant tests, headroom and breach probabilities.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType, forecast_covenant
>>> from finstack_quant.reporting import plots
>>> terms = CovenantSpec(Covenant(CovenantType.max_debt_to_ebitda(4.5), "Leverage"), "debt")
>>> series = pd.DataFrame({"debt": [4.2, 4.8]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"]))
>>> forecast = forecast_covenant(terms, series)
>>> ax = Figure().subplots()
>>> plots.covenant_headroom(forecast, ax=ax) is ax
True
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING

from ._style import _MUTED, _axes, _closing_dates, _legend, _percent, _period_ticks

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.covenants import CovenantForecast
    from finstack_quant.statements import MonteCarloBreachResult
    from finstack_quant.statements_analytics import StatementCovenantAssessment


def _projection(forecast: CovenantForecast) -> list[float | None]:
    values = forecast.projected_values
    if not any(v is not None for v in values):
        raise ValueError(f"No active projected observations for {forecast.covenant_id!r}.")
    return values


def covenant_test(forecast: CovenantForecast, *, ax: Axes | None = None) -> Axes:
    """Compare a projected covenant metric with the limit in force at each test.

    Parameters
    ----------
    forecast : CovenantForecast
        Output of forecast_covenant. Projected observations and thresholds
        share the covenant's metric units. Inactive dates interrupt the
        projection. Limits describe test dates, including scheduled resets.
    ax : Axes or None
        Destination axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Dated observations and the contractual threshold path.

    Raises:
    ------
    ValueError
        If the forecast has no projected observations.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType, forecast_covenant
    >>> from finstack_quant.reporting import plots
    >>> terms = CovenantSpec(Covenant(CovenantType.max_debt_to_ebitda(4.5), "Leverage"), "ratio")
    >>> frame = pd.DataFrame({"ratio": [4.0, 4.8]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"]))
    >>> forecast = forecast_covenant(terms, frame)
    >>> ax = plots.covenant_test(forecast, ax=Figure().subplots())
    >>> ax.lines[1].get_ydata().tolist()
    [4.5, 4.5]
    """
    import numpy as np

    values = [nan if v is None else v for v in _projection(forecast)]
    dates = np.asarray(forecast.test_dates, dtype="datetime64[D]")
    ax = _axes(ax, title="Covenant test", xlabel="Test date", ylabel="Metric value")
    ax.plot(dates, values, marker="o", label=forecast.covenant_id)
    bound = forecast.comparator.replace("_", " ")
    ax.step(dates, forecast.thresholds, where="post", marker="_", linestyle="--", label=f"Limit · {bound}")
    _closing_dates(ax, dates)
    _legend(ax)
    return ax


def covenant_headroom(
    result: CovenantForecast | StatementCovenantAssessment, *, covenant_id: str | None = None, ax: Axes | None = None
) -> Axes:
    """Track a covenant's signed cushion in the original metric units.

    Parameters
    ----------
    result : CovenantForecast or StatementCovenantAssessment
        Native forecast or dated statement assessment. Headroom is positive
        on the passing side of a numeric limit and negative on the failing
        side. Missing, incomplete and inactive tests leave gaps.
    covenant_id : str or None
        Exact covenant identifier. Required for multiple covenants and
        inferred for a single covenant when omitted.
    ax : Axes or None
        Existing axes. Overlay only covenants measured in the same units.
        Omit to create a figure.

    Returns:
    -------
    Axes
        Raw headroom at each scheduled test date, with a zero guide.

    Raises:
    ------
    ValueError
        If the covenant selection is ambiguous or no numeric cushions exist.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType, forecast_covenant
    >>> from finstack_quant.reporting import plots
    >>> terms = CovenantSpec(Covenant(CovenantType.min_interest_coverage(3.0), "ICR"), "ratio")
    >>> frame = pd.DataFrame({"ratio": [3.5, 2.5]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"]))
    >>> ax = plots.covenant_headroom(forecast_covenant(terms, frame), ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist()
    [0.5, -0.5]
    """
    import numpy as np

    from finstack_quant.covenants import CovenantForecast

    if isinstance(result, CovenantForecast):
        if covenant_id is not None and covenant_id != result.covenant_id:
            raise ValueError(f"This forecast contains only {result.covenant_id!r}.")
        covenant_id = result.covenant_id
        dates = np.asarray(result.test_dates, dtype="datetime64[D]")
        values = np.asarray(result.headroom_raw, dtype=float)
    else:
        table = result.to_pandas()
        if covenant_id is None:
            ids = table["covenant_id"].unique()
            if len(ids) != 1:
                raise ValueError("Select one covenant_id from the statement assessment.")
            covenant_id = str(ids[0])
        selected = table.loc[table["covenant_id"] == covenant_id]
        dates = selected["date"].to_numpy(dtype="datetime64[D]")
        values = selected["headroom_raw"].to_numpy(dtype=float, na_value=nan)
    if not np.isfinite(values).any():
        raise ValueError(f"No numeric headroom for {covenant_id!r}.")
    ax = _axes(ax, title="Covenant headroom", xlabel="Test date", ylabel="Cushion (metric units)")
    ax.plot(dates, values, marker="o", label=covenant_id)
    ax.axhline(0, color=_MUTED, linewidth=0.9)
    _closing_dates(ax, dates)
    _legend(ax)
    return ax


def breach_probability(forecast: CovenantForecast | MonteCarloBreachResult, *, ax: Axes | None = None) -> Axes:
    """Show the probability of a breach at each active test date or forecast period.

    Parameters
    ----------
    forecast : CovenantForecast or MonteCarloBreachResult
        Result of forecast_covenant or MonteCarloResults.evaluate_breach.
        Probabilities are marginal at each test. Deterministic tests report
        zero or one. A breach remains visible when a ratio is undefined.
        An absent projection with zero probability leaves a gap.
    ax : Axes or None
        Existing axes. Omit to create a figure.

    Returns:
    -------
    Axes
        Decimal probabilities displayed as percentages. Covenant error bars
        show one Monte Carlo standard error when supplied and positive.
        For statement simulations, the dashed guide is the fraction of paths
        with at least one breach over the full forecast horizon.

    Raises:
    ------
    ValueError
        If the forecast has neither projected observations nor a positive
        breach probability, or the simulation has no tested periods.
    ModuleNotFoundError
        If Matplotlib is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType, forecast_covenant
    >>> from finstack_quant.reporting import plots
    >>> terms = CovenantSpec(Covenant(CovenantType.max_debt_to_ebitda(4.5), "Leverage"), "ratio")
    >>> frame = pd.DataFrame({"ratio": [4.0, 4.8]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"]))
    >>> ax = plots.breach_probability(forecast_covenant(terms, frame), ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist()
    [0.0, 1.0]
    """
    import numpy as np

    from finstack_quant.statements import MonteCarloBreachResult

    if isinstance(forecast, MonteCarloBreachResult):
        periods = forecast.by_period
        if not periods:
            raise ValueError("The simulation has no tested periods.")
        ax = _axes(ax, title="Breach probability", xlabel="Forecast period", ylabel="Probability")
        (line,) = ax.plot(range(len(periods)), list(periods.values()), marker="o", label=forecast.metric)
        ax.axhline(
            forecast.overall_probability, ls="--", color=line.get_color(), label=f"{forecast.metric} · any period"
        )
        _period_ticks(ax, list(periods))
    else:
        dates = np.asarray(forecast.test_dates, dtype="datetime64[D]")
        values = [
            p if v is not None or p > 0 else nan
            for v, p in zip(forecast.projected_values, forecast.breach_probability, strict=True)
        ]
        if not np.isfinite(values).any():
            raise ValueError("No active covenant tests or reported breaches.")
        errors = forecast.breach_probability_stderr
        ax = _axes(ax, title="Breach probability", xlabel="Test date", ylabel="Probability")
        (line,) = ax.plot(dates, values, marker="o", label=forecast.covenant_id)
        if any(errors):
            ax.errorbar(dates, values, yerr=errors, fmt="none", capsize=3, color=line.get_color(), label="±1 SE")
        _closing_dates(ax, dates)
    ax.set_ylim(-0.03, 1.03)
    _percent(ax)
    _legend(ax)
    return ax
