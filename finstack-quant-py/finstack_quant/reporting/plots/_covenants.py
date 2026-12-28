"""Dated covenant tests, headroom and breach probabilities.

Examples:
--------
>>> import pandas as pd
>>> from matplotlib.figure import Figure
>>> from finstack_quant.covenants import (
...     Covenant,
...     CovenantForecastConfig,
...     CovenantSpec,
...     CovenantType,
...     forecast_covenant,
... )
>>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "Leverage", "maintenance", "3M", True, 30)
>>> terms = CovenantSpec.with_metric(cov, "debt").with_denominator_metric("ebitda")
>>> series = pd.DataFrame(
...     {"debt": [4.2, 4.8], "ebitda": [100.0, 100.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
... )
>>> cfg = CovenantForecastConfig.deterministic("maintenance")
>>> forecast = forecast_covenant(terms, series, cfg)
>>> ax = Figure().subplots()
>>> forecast.plot.headroom(ax=ax) is ax
True
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING, SupportsFloat

from ._accessor import _ObjectPlots
from ._style import _MUTED, _axes, _closing_dates, _legend, _percent, _period_ticks

if TYPE_CHECKING:
    from matplotlib.axes import Axes
    import numpy as np
    import numpy.typing as npt

    from finstack_quant.covenants import CovenantForecast
    from finstack_quant.statements import MonteCarloBreachResult
    from finstack_quant.statements_analytics import StatementCovenantAssessment


def _to_float(value: object) -> float:
    """Convert a ``CovenantValue`` (``Money | Decimal | float | int | None``) to ``float``."""
    if value is None:
        return nan
    amount = getattr(value, "amount", None)
    if amount is not None:
        return float(amount)
    if isinstance(value, SupportsFloat):
        return float(value)
    raise TypeError(f"Expected numeric covenant value or Money, got {type(value).__name__}")


def _headroom(
    covenant: str, dates: npt.NDArray[np.datetime64], values: npt.NDArray[np.float64], ax: Axes | None
) -> Axes:
    import numpy as np

    if not np.isfinite(values).any():
        raise ValueError(f"No numeric headroom for {covenant!r}.")
    ax = _axes(ax, title="Covenant headroom", xlabel="Test date", ylabel="Cushion (metric units)")
    ax.plot(dates, values, marker="o", label=covenant)
    ax.axhline(0, color=_MUTED, linewidth=0.9)
    _closing_dates(ax, dates)
    _legend(ax)
    return ax


def _probability_axis(ax: Axes) -> Axes:
    ax.set_ylim(-0.03, 1.03)
    _percent(ax)
    _legend(ax)
    return ax


class CovenantForecastPlots(_ObjectPlots):
    """Charts of a ``CovenantForecast``, reached as ``forecast.plot``.

    ``forecast.plot()`` compares the projected metric with its limit,
    ``forecast.plot.headroom()`` shows the cushion, and
    ``forecast.plot.breach_probability()`` the chance of a breach at each test.

    Examples:
    --------
    >>> import pandas as pd
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     forecast_covenant,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "Leverage", "maintenance", "3M", True, 30)
    >>> terms = CovenantSpec.with_metric(cov, "ratio").with_denominator_metric("ebitda")
    >>> frame = pd.DataFrame(
    ...     {"ratio": [4.0, 4.8], "ebitda": [100.0, 100.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
    ... )
    >>> cfg = CovenantForecastConfig.deterministic("maintenance")
    >>> forecast = forecast_covenant(terms, frame, cfg)
    >>> ax = forecast.plot(ax=Figure().subplots())
    >>> ax.lines[1].get_ydata().tolist()
    [4.5, 4.5]
    """

    __slots__ = ()
    _obj: CovenantForecast

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare a projected covenant metric with the limit in force at each test.

        Projected observations and thresholds share the covenant's metric units.
        Inactive dates interrupt the projection. Limits describe test dates,
        including scheduled resets.

        Parameters
        ----------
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
        """
        import numpy as np

        forecast = self._obj
        if all(v is None for v in forecast.projected_values):
            raise ValueError(f"No active projected observations for {forecast.covenant_id!r}.")
        values = [_to_float(v) for v in forecast.projected_values]
        limits = [_to_float(t) for t in forecast.thresholds]
        dates = np.asarray(forecast.test_dates, dtype="datetime64[D]")
        ax = _axes(ax, title="Covenant test", xlabel="Test date", ylabel="Metric value")
        ax.plot(dates, values, marker="o", label=forecast.covenant_id)
        limit_label = "Limit" if forecast.comparator is None else f"Limit · {forecast.comparator.replace('_', ' ')}"
        ax.step(dates, limits, where="post", marker="_", linestyle="--", label=limit_label)
        _closing_dates(ax, dates)
        _legend(ax)
        return ax

    def headroom(self, *, ax: Axes | None = None) -> Axes:
        """Track the covenant's signed cushion in the original metric units.

        Headroom is positive on the passing side of the limit and negative on the
        failing side. Inactive tests leave gaps.

        Parameters
        ----------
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
            If the forecast has no numeric cushions.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import pandas as pd
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.covenants import (
        ...     Covenant,
        ...     CovenantForecastConfig,
        ...     CovenantSpec,
        ...     CovenantType,
        ...     forecast_covenant,
        ... )
        >>> cov = Covenant(CovenantType.min_interest_coverage(3.0), "ICR", "maintenance", "3M", True, 30)
        >>> terms = CovenantSpec.with_metric(cov, "ratio").with_denominator_metric("interest")
        >>> frame = pd.DataFrame(
        ...     {"ratio": [3.5, 2.5], "interest": [10.0, 10.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
        ... )
        >>> cfg = CovenantForecastConfig.deterministic("maintenance")
        >>> ax = forecast_covenant(terms, frame, cfg).plot.headroom(ax=Figure().subplots())
        >>> ax.lines[0].get_ydata().tolist()
        [0.5, -0.5]
        """
        import numpy as np

        forecast = self._obj
        dates = np.asarray(forecast.test_dates, dtype="datetime64[D]")
        raw = [_to_float(v) for v in forecast.headroom_raw]
        return _headroom(forecast.covenant_id, dates, np.asarray(raw, dtype=float), ax)

    def breach_probability(self, *, ax: Axes | None = None) -> Axes:
        """Show the probability of a breach at each active test date.

        Probabilities are marginal at each test. Deterministic tests report zero or
        one. A breach remains visible when a ratio is undefined. An absent
        projection with zero probability leaves a gap.

        Parameters
        ----------
        ax : Axes or None
            Existing axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Decimal probabilities displayed as percentages. Error bars show one
            Monte Carlo standard error when supplied and positive.

        Raises:
        ------
        ValueError
            If the forecast has neither projected observations nor a positive
            breach probability.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import pandas as pd
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.covenants import (
        ...     Covenant,
        ...     CovenantForecastConfig,
        ...     CovenantSpec,
        ...     CovenantType,
        ...     forecast_covenant,
        ... )
        >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "Leverage", "maintenance", "3M", True, 30)
        >>> terms = CovenantSpec.with_metric(cov, "ratio").with_denominator_metric("ebitda")
        >>> frame = pd.DataFrame(
        ...     {"ratio": [4.0, 4.8], "ebitda": [100.0, 100.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
        ... )
        >>> cfg = CovenantForecastConfig.deterministic("maintenance")
        >>> ax = forecast_covenant(terms, frame, cfg).plot.breach_probability(ax=Figure().subplots())
        >>> ax.lines[0].get_ydata().tolist()
        [0.0, 1.0]
        """
        import numpy as np

        forecast = self._obj
        dates = np.asarray(forecast.test_dates, dtype="datetime64[D]")
        values = [
            nan if p is None else (p if v is not None or p > 0 else nan)
            for v, p in zip(forecast.projected_values, forecast.breach_probability, strict=True)
        ]
        if not np.isfinite(values).any():
            raise ValueError("No active covenant tests or reported breaches.")
        errors = forecast.breach_probability_stderr
        ax = _axes(ax, title="Breach probability", xlabel="Test date", ylabel="Probability")
        (line,) = ax.plot(dates, values, marker="o", label=forecast.covenant_id)
        if any(e is not None and e > 0 for e in errors):
            yerr = [0.0 if e is None else e for e in errors]
            ax.errorbar(dates, values, yerr=yerr, fmt="none", capsize=3, color=line.get_color(), label="±1 SE")
        _closing_dates(ax, dates)
        return _probability_axis(ax)


class StatementCovenantAssessmentPlots(_ObjectPlots):
    """Charts of a ``StatementCovenantAssessment``, reached as ``assessment.plot``.

    ``assessment.plot(covenant_id=...)`` tracks one covenant's headroom.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantEngine, CovenantTemplate
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import StatementCovenantSpec, assess_statement_covenants
    >>> builder = ModelBuilder("borrower").periods("2025Q1..Q2", None).source_snapshot("approved-forecast")
    >>> builder = builder.value("ratio", [("2025Q1", 3.0), ("2025Q2", 5.0)])
    >>> model = builder.value("ebitda", [("2025Q1", 100.0), ("2025Q2", 100.0)]).build()
    >>> results = Evaluator().evaluate_with_market(model, MarketContext(), "2024-12-31", "2024-12-31")
    >>> spec = StatementCovenantSpec(
    ...     scope="incurrence",
    ...     covenant_ids=["max_total_leverage"],
    ...     periods=["2025Q1", "2025Q2"],
    ...     observed_through="2024-12-31",
    ...     bindings={
    ...         "total_leverage": {"node": "ratio", "unit": {"kind": "ratio"}},
    ...         "ebitda": {"node": "ebitda", "unit": {"kind": "ratio"}},
    ...     },
    ... )
    >>> terms = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "incurrence",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": None,
    ...     "consequences": [],
    ... }
    >>> policy = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": terms("max_total_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": terms("max_senior_leverage"),
    ...         "threshold": 2.5,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": terms("negative"), "description": "No liens"},
    ...     conflict_policy=policy,
    ... )
    >>> engine = CovenantEngine.from_template(tmpl)
    >>> assessment = assess_statement_covenants(engine, model, results, spec)
    >>> assessment.plot(ax=Figure().subplots()).lines[0].get_ydata().tolist()
    [1.0, -1.0]
    """

    __slots__ = ()
    _obj: StatementCovenantAssessment

    def __call__(self, *, covenant_id: str | None = None, ax: Axes | None = None) -> Axes:
        """Track a covenant's signed cushion in the original metric units.

        Headroom is positive on the passing side of a numeric limit and negative on
        the failing side. Missing, incomplete and inactive tests leave gaps.

        Parameters
        ----------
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
        """
        table = self._obj.to_pandas()
        if covenant_id is None:
            ids = table["covenant_id"].unique()
            if len(ids) != 1:
                raise ValueError("Select one covenant_id from the statement assessment.")
            covenant_id = str(ids[0])
        selected = table.loc[table["covenant_id"] == covenant_id]
        dates = selected["date"].to_numpy(dtype="datetime64[D]")
        return _headroom(covenant_id, dates, selected["headroom_raw"].to_numpy(dtype=float, na_value=nan), ax)


class MonteCarloBreachResultPlots(_ObjectPlots):
    """Charts of a ``MonteCarloBreachResult``, reached as ``breach.plot``.

    ``breach.plot()`` shows the chance of a breach in each period and over the
    whole horizon.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.statements import MonteCarloBreachResult
    >>> breach = MonteCarloBreachResult.from_json(
    ...     '{"metric":"leverage","overall_probability":0.3,"by_period":{"2025Q1":0.1,"2025Q2":0.25},'
    ...     '"breached_paths":30,"undefined_base_paths":0,"n_paths":100}'
    ... )
    >>> breach.plot(ax=Figure().subplots()).lines[0].get_ydata().tolist()
    [0.1, 0.25]
    """

    __slots__ = ()
    _obj: MonteCarloBreachResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show the probability of a breach in each forecast period.

        Probabilities are marginal in each period.

        Parameters
        ----------
        ax : Axes or None
            Existing axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Decimal probabilities displayed as percentages. The dashed guide is
            the fraction of paths with at least one breach over the full forecast
            horizon.

        Raises:
        ------
        ValueError
            If the simulation has no tested periods.
        ModuleNotFoundError
            If Matplotlib is unavailable.
        """
        breach = self._obj
        periods = breach.by_period
        if not periods:
            raise ValueError("The simulation has no tested periods.")
        ax = _axes(ax, title="Breach probability", xlabel="Forecast period", ylabel="Probability")
        (line,) = ax.plot(range(len(periods)), list(periods.values()), marker="o", label=breach.metric)
        ax.axhline(breach.overall_probability, ls="--", color=line.get_color(), label=f"{breach.metric} · any period")
        _period_ticks(ax, list(periods))
        return _probability_axis(ax)
