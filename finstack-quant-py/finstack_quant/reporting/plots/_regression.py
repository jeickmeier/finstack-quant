"""Regression diagnostics using estimates and uncertainty supplied by Econ.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
>>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
>>> left, right = Figure().subplots(1, 2)
>>> fit.plot(ax=left) is left and fit.plot.residuals(ax=right) is right
True
"""

from __future__ import annotations

from collections.abc import Mapping
from math import isfinite
from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _INK, _MUTED, _axes, _integer_ticks, _intervals, _legend

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import MetricTest
    from finstack_quant.econ import (
        CorrelogramFit,
        DidFit,
        FeFit,
        IvFit,
        LinearFit,
        LogitFit,
        QuantileFit,
        RobustFit,
        RollingFit,
    )


def metric_tests(
    tests: Mapping[str, MetricTest], *, xlabel: str = "Estimate", factor: float = 1.0, ax: Axes | None = None
) -> Axes:
    """Compare bootstrap metric estimates and their confidence intervals across labelled tests.

    Parameters
    ----------
    tests : mapping of str to MetricTest
        Nonempty mapping of labels to ``econ.metric_test`` results, drawn top
        to bottom in mapping order. Use the same metric units, confidence
        level and null value throughout. The plotted estimate is the first
        sample's metric for a single series or A minus B for a paired test.
    xlabel : str
        Horizontal axis label naming the displayed units, such as
        "Monthly return over the index (bp)". Defaults to "Estimate".
    factor : float
        Positive display multiplier for the tick labels only, such as
        ``1e4`` to read decimal returns in basis points. The plotted data
        keep the tests' native units. Defaults to 1.
    ax : Axes or None
        Matplotlib panel to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        Each estimate with its interval and a dashed line at the tested
        null value.

    Raises:
    ------
    KeyError
        A result lacks ``level``, ``null_value``, ``estimate``, ``lower`` or ``upper``.
    ValueError
        If no tests are supplied, the factor is not positive and finite, or
        the tests differ in confidence level or null value.
    ModuleNotFoundError
        If Matplotlib is unavailable. Install finstack-quant-py[plots].

    Examples:
    --------
    >>> from statistics import fmean
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import plots
    >>> spec = {"block_length": 2, "replications": 99, "seed": 7}
    >>> test = econ.metric_test([0.01, 0.02, -0.01, 0.03, 0.0, 0.02], None, fmean, spec)
    >>> ax = plots.metric_tests({"Fund": test}, xlabel="Mean return (bp)", factor=1e4, ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Mean return (bp)'
    """
    if not tests:
        raise ValueError("Supply at least one metric test.")
    if not (isfinite(factor) and factor > 0):
        raise ValueError("The display factor must be positive and finite.")
    levels = {test["level"] for test in tests.values()}
    nulls = {test["null_value"] for test in tests.values()}
    if len(levels) != 1 or len(nulls) != 1:
        raise ValueError("Compare tests with one confidence level and one null value.")
    ax = _axes(ax, title="Metric tests", xlabel=xlabel, ylabel="", grid="x")
    ax.axvline(nulls.pop(), color=_MUTED, linewidth=0.9, linestyle="--")
    positions = range(len(tests) - 1, -1, -1)
    ax.set_yticks(positions, labels=list(tests))
    rows = zip(
        positions,
        [t["estimate"] for t in tests.values()],
        [t["lower"] for t in tests.values()],
        [t["upper"] for t in tests.values()],
        strict=True,
    )
    _intervals(ax, rows, levels.pop(), horizontal=True)
    if factor != 1.0:
        from matplotlib.ticker import FuncFormatter

        ax.xaxis.set_major_formatter(FuncFormatter(lambda x, _: f"{x * factor:z,.6g}"))
    ax.margins(y=0.16)
    return ax


def coefficients(
    fits: Mapping[str, LinearFit],
    *,
    term: str | None = None,
    reference: float = 0.0,
    xlabel: str = "Estimate",
    ax: Axes | None = None,
) -> Axes:
    """Compare regression coefficients and pointwise confidence intervals in a forest plot.

    Parameters
    ----------
    fits : mapping of str to LinearFit
        One or more regressions in top-to-bottom display order. Use the same
        confidence level and comparable coefficient units throughout. Pass
        the ``.fit`` attribute of instrumental-variable or fixed-effects results.
    term : str or None
        Exact entry in each model's ``names``, such as ``"intercept"``. Omit
        only when each fit has a single coefficient. In that case the plot
        selects each fit's sole estimate even if the names differ.
    reference : float
        Vertical reference value in coefficient units, such as a known true
        effect. Defaults to zero.
    xlabel : str
        Horizontal axis label naming the coefficient units. Defaults to
        "Estimate".
    ax : Axes or None
        Matplotlib panel to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        Each estimate against the vertical reference. Crosses mark estimates
        without pointwise confidence intervals.

    Raises:
    ------
    ModuleNotFoundError
        If Matplotlib is unavailable. Install finstack-quant-py[plots].
    TypeError
        If ``fits`` is not a mapping.
    AttributeError
        A mapping value lacks the linear fit attributes, for example when
        an instrumental-variable result is supplied without selecting ``.fit``.
    ValueError
        If the mapping is empty, the fits use different confidence levels,
        or ``term`` is absent from a fit or needed to choose a coefficient.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import plots
    >>> spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
    >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
    >>> ax = Figure().subplots()
    >>> fit.plot(ax=ax) is ax
    True
    >>> other = econ.linear([[-2], [-1], [0], [1], [2]], [1, 0, 2, 4, 5], spec)
    >>> ax = plots.coefficients({"A": fit, "B": other}, term="market", reference=1.0, ax=Figure().subplots())
    >>> [label.get_text() for label in ax.get_yticklabels()]
    ['A', 'B']
    """
    if not isinstance(fits, Mapping):
        raise TypeError("Supply a mapping of labels to fits. Use fit.plot() for a single fit.")
    if not fits:
        raise ValueError("Supply at least one fit.")
    levels = {model.level for model in fits.values()}
    if len(levels) != 1:
        raise ValueError("Compare fits estimated at one confidence level.")
    names, estimates, lower, upper = [], [], [], []
    for label, model in fits.items():
        terms = model.names
        if term is None and len(terms) != 1:
            raise ValueError("Name the term to compare across fits with several coefficients.")
        if term is not None and term not in terms:
            raise ValueError(f"Coefficient {term!r} is absent from the {label!r} fit.")
        i = 0 if term is None else terms.index(term)
        names.append(label)
        estimates.append(model.coefficients[i])
        lower.append(model.lower[i])
        upper.append(model.upper[i])
    level = levels.pop()
    title = f"Coefficient comparison · {term}" if term else "Coefficient comparison"
    return _coefficient_panel(names, estimates, lower, upper, level, title, reference, xlabel, ax)


def _coefficient_axes(
    names: list[str], title: str, reference: float, xlabel: str, ax: Axes | None
) -> tuple[Axes, range]:
    """Place the first term at the top and keep predictor labels literal."""
    if not names:
        raise ValueError("No coefficients to plot.")
    own_figure = ax is None
    ax = _axes(ax, title=title, xlabel=xlabel, ylabel="", grid="x")
    if own_figure and len(names) > 8 and (figure := ax.get_figure(root=True)) is not None:
        figure.set_figheight(min(36, 1.6 + 0.3 * len(names)))
    ax.axvline(reference, color=_MUTED, linewidth=0.9)
    positions = range(len(names) - 1, -1, -1)
    ax.set_yticks(positions, labels=names, parse_math=False, usetex=False)
    ax.margins(y=0.16)
    return ax, positions


def _coefficient_panel(
    names: list[str],
    estimates: list[float],
    lower: list[float | None],
    upper: list[float | None],
    level: float,
    title: str,
    reference: float,
    xlabel: str,
    ax: Axes | None,
) -> Axes:
    ax, positions = _coefficient_axes(names, title, reference, xlabel, ax)
    rows = zip(positions, estimates, lower, upper, strict=True)
    _intervals(ax, rows, level, horizontal=True)
    return ax


def _fitted_coefficients(fit: LinearFit, title: str, reference: float, xlabel: str, ax: Axes | None) -> Axes:
    return _coefficient_panel(
        fit.names, fit.coefficients, fit.lower, fit.upper, fit.level, title, reference, xlabel, ax
    )


class LinearFitPlots(_ObjectPlots):
    """Compare regression coefficients and pointwise confidence intervals in a forest plot.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
    >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
    >>> ax = Figure().subplots()
    >>> fit.plot(ax=ax) is ax
    True
    """

    __slots__ = ()
    _obj: LinearFit

    def __call__(self, *, reference: float = 0.0, xlabel: str = "Estimate", ax: Axes | None = None) -> Axes:
        """Compare regression coefficients and pointwise confidence intervals in a forest plot.

        Parameters
        ----------
        reference : float
            Vertical reference value in coefficient units, such as a known true
            effect. Defaults to zero.
        xlabel : str
            Horizontal axis label naming the coefficient units. Defaults to
            "Estimate".
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Estimates in fitted order against the vertical reference.
            Crosses mark estimates without pointwise confidence intervals.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If coefficient names, estimates and confidence limits differ in
            length.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
        >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
        >>> ax = Figure().subplots()
        >>> fit.plot(ax=ax) is ax
        True
        """
        return _fitted_coefficients(self._obj, "Regression coefficients", reference, xlabel, ax)

    def residuals(self, *, ax: Axes | None = None) -> Axes:
        """Inspect the sign and dispersion of regression residuals in source row order.

        Parameters
        ----------
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Observed minus fitted values in response units by zero-based
            input row, with a horizontal zero reference.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If the row indices and residuals differ in length.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
        >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
        >>> ax = Figure().subplots()
        >>> fit.plot.residuals(ax=ax) is ax
        True
        """
        fit = self._obj
        ax = _axes(ax, title="Regression residuals", xlabel="Source row", ylabel="Residual")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        ax.scatter(fit.rows, fit.residuals, s=24, alpha=0.75)
        _integer_ticks(ax)
        return ax

    def influence(self, *, ax: Axes | None = None) -> Axes:
        """Locate influential observations by leverage, raw residual and Cook's distance.

        Parameters
        ----------
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Leverage on the horizontal axis and residuals in response units
            on the vertical axis. Marker area increases with Cook's distance.
            Crosses mark unavailable distances. The annotation identifies
            the zero-based source row with the largest positive distance, if any.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If leverage is absent or the observation arrays differ in length.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> spec = {"names": ["market"], "intercept": True, "covariance": "hc0", "level": 0.95}
        >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
        >>> ax = Figure().subplots()
        >>> fit.plot.influence(ax=ax) is ax
        True
        """
        fit = self._obj
        leverage = fit.leverage
        if leverage is None:
            raise ValueError("Influence requires leverage from econ.linear")
        distances = fit.cooks_distance
        if distances is None:
            distances = [None] * len(leverage)
        available = []
        missing = []
        for x, y, row, distance in zip(leverage, fit.residuals, fit.rows, distances, strict=True):
            if distance is None:
                missing.append((x, y))
            else:
                available.append((x, y, row, distance))
        ax = _axes(ax, title="Observation influence", xlabel="Leverage", ylabel="Residual")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        if available:
            x, y, row, largest = max(available, key=lambda point: point[3])
            sizes = [20 + 240 * (point[3] / largest) if largest > 0 else 20 for point in available]
            ax.scatter(
                [p[0] for p in available], [p[1] for p in available], s=sizes, alpha=0.65, label="Cook's distance"
            )
            if largest > 0:
                ax.annotate(
                    f"Row {row} · D = {largest:.3g}",
                    (x, y),
                    xytext=(0, 12),
                    textcoords="offset points",
                    ha="right" if x > sum(ax.get_xlim()) / 2 else "left",
                    fontsize="small",
                    color=_INK,
                )
        if missing:
            ax.scatter([p[0] for p in missing], [p[1] for p in missing], marker="x", label="Distance unavailable")
        ax.margins(y=0.18)
        _legend(ax)
        return ax


def _bootstrap_coefficients(
    fit: RobustFit | QuantileFit,
    title: str,
    reference: float,
    xlabel: str,
    ax: Axes | None,
    term: str | None = None,
) -> Axes:
    """Keep the engine's estimates and bootstrap limits together when selecting terms."""
    rows = fit.to_arrow().to_records()
    if term is not None:
        rows = [row for row in rows if row["term"] == term]
        if not rows:
            raise ValueError(f"Unknown coefficient {term!r}. Choose from {fit.names}.")
    labels = [f"{row['term']} · τ={row['quantile']}" if "quantile" in row else row["term"] for row in rows]
    ax, positions = _coefficient_axes(labels, title, reference, xlabel, ax)
    bootstrap = fit.uncertainty
    if bootstrap is None:
        ax.plot([row["estimate"] for row in rows], positions, "o", label="Estimate only")
        _legend(ax)
    else:
        points = ((y, row["estimate"], row["lower"], row["upper"]) for y, row in zip(positions, rows, strict=True))
        _intervals(ax, points, bootstrap["level"], horizontal=True, band="pointwise percentile CI")
    return ax


class RobustFitPlots(_ObjectPlots):
    """Display the fitted Huber coefficients and any pointwise bootstrap intervals.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> fit = econ.robust([], [1, 2, 3, 4, 5], {"names": [], "intercept": True})
    >>> ax = fit.plot(xlabel="Sales (USD m)", ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Sales (USD m)'
    """

    __slots__ = ()
    _obj: RobustFit

    def __call__(self, *, reference: float = 0.0, xlabel: str = "Estimate", ax: Axes | None = None) -> Axes:
        """Plot Huber estimates in fitted term order, with the intercept first when present.

        Parameters
        ----------
        reference : float
            Vertical reference in the original coefficient units. Defaults to zero.
        xlabel : str
            Label for the horizontal coefficient scale. Defaults to "Estimate".
        ax : Axes or None
            Matplotlib axes to reuse. Omit to create a new figure.

        Returns:
        -------
        Axes
            Points show fitted coefficients. Bars show pointwise percentile limits
            when supplied. Crosses mark suppressed bootstrap inference.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If the fit has no terms or the coefficient and bootstrap dimensions disagree.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> fit = econ.robust([], [1, 2, 3, 4, 5], {"names": [], "intercept": True})
        >>> ax = Figure().subplots()
        >>> fit.plot(reference=3.0, ax=ax) is ax
        True
        """
        return _bootstrap_coefficients(self._obj, "Huber coefficients", reference, xlabel, ax)


class LogitFitPlots(_ObjectPlots):
    """Show binary logit coefficients and available model-based standard errors.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> fit = econ.logit([], [0, 1, 1, 1], {"names": [], "intercept": True})
    >>> fit.plot(ax=Figure().subplots()).get_xlabel()
    'Log odds'
    """

    __slots__ = ()
    _obj: LogitFit

    def __call__(self, *, reference: float = 0.0, xlabel: str = "Log odds", ax: Axes | None = None) -> Axes:
        """Draw log-odds coefficients with one standard error on either side when available.

        Parameters
        ----------
        reference : float
            Vertical reference on the log-odds scale. The default zero corresponds
            to no change in event odds for a one-unit increase in a predictor.
        xlabel : str
            Horizontal axis label. Defaults to "Log odds". Slopes measure changes
            per original predictor unit. The intercept is the log odds at zero predictors.
        ax : Axes or None
            Matplotlib axes to reuse. Omit to create a new figure.

        Returns:
        -------
        Axes
            Estimates in term order. Penalized slopes suppress standard errors
            for the entire fit, leaving only the estimates.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If the fit has invalid terms, inconsistent diagnostics or mismatched
            estimate and standard error dimensions.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> fit = econ.logit([[0], [0], [1], [1]], [0, 0, 1, 1], {"names": ["event"], "intercept": True, "ridge": 1})
        >>> ax = Figure().subplots()
        >>> fit.plot(ax=ax) is ax
        True
        """
        columns = self._obj.to_arrow().to_dict()
        ax, positions = _coefficient_axes(columns["term"], "Logit coefficients", reference, xlabel, ax)
        errors = columns["std_error"]
        if all(value is None for value in errors):
            ax.plot(columns["estimate"], positions, "o", label="Estimate only")
        else:
            ax.errorbar(columns["estimate"], positions, xerr=errors, fmt="o", label="Estimate ± 1 SE")
        _legend(ax)
        return ax


class QuantileFitPlots(_ObjectPlots):
    """Compare conditional quantile regression coefficients at the fitted probabilities.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"names": [], "intercept": True, "quantiles": [0.25, 0.75]}
    >>> fit = econ.quantile([], [0, 1, 3, 5, 100], spec)
    >>> ax = fit.plot("intercept", ax=Figure().subplots())
    >>> [tick.get_text() for tick in ax.get_yticklabels()]
    ['intercept · τ=0.25', 'intercept · τ=0.75']
    """

    __slots__ = ()
    _obj: QuantileFit

    def __call__(
        self, term: str | None = None, *, reference: float = 0.0, xlabel: str = "Estimate", ax: Axes | None = None
    ) -> Axes:
        """Show each term at successive quantiles with available percentile bounds.

        Parameters
        ----------
        term : str or None
            Exact coefficient name to compare across quantiles, such as "intercept".
            Omit to show every term in fitted order within each quantile.
        reference : float
            Vertical reference in coefficient units, shared by every quantile.
            Defaults to zero.
        xlabel : str
            Horizontal label for the original coefficient units. Defaults to "Estimate".
        ax : Axes or None
            Matplotlib axes to reuse. Omit to create a new figure.

        Returns:
        -------
        Axes
            One row per probability and selected coefficient, in increasing probability
            order. Bars show pointwise bootstrap intervals. Crosses indicate suppressed
            intervals. Fits without resampling show only estimates.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If the term is unknown, the fit is empty or coefficient and interval
            dimensions disagree.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> spec = {"names": [], "intercept": True, "quantiles": [0.25, 0.75], "bootstrap": {"seed": 42}}
        >>> fit = econ.quantile([], [0, 1, 3, 5, 100], spec)
        >>> ax = Figure().subplots()
        >>> fit.plot(ax=ax) is ax
        True
        """
        return _bootstrap_coefficients(self._obj, "Quantile coefficients", reference, xlabel, ax, term)


class RollingFitPlots(_ObjectPlots):
    """Track a rolling regression exposure and its pointwise HAC confidence band.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> x = [[i] for i in range(1, 9)]
    >>> spec = {
    ...     "names": ["market"],
    ...     "intercept": True,
    ...     "window": 4,
    ...     "bandwidth": 1,
    ...     "kernel": "bartlett",
    ...     "level": 0.95,
    ... }
    >>> fit = econ.rolling_linear(x, [1, 4, 3, 8, 9, 8, 10, 13], spec)
    >>> fit.plot("market", ax=Figure().subplots()).get_ylabel()
    'Coefficient'
    """

    __slots__ = ()
    _obj: RollingFit

    def __call__(self, name: str, *, ax: Axes | None = None) -> Axes:
        """Track a rolling regression exposure and its pointwise HAC confidence band.

        Parameters
        ----------
        name : str
            Exact fitted coefficient label, including "intercept" when fitted.
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Coefficient path in fitted units by inclusive window end period.
            Crosses mark estimates without pointwise confidence limits.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If name is absent from the fitted coefficients.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> x = [[i] for i in range(1, 9)]
        >>> spec = {
        ...     "names": ["market"],
        ...     "intercept": True,
        ...     "window": 4,
        ...     "bandwidth": 1,
        ...     "kernel": "bartlett",
        ...     "level": 0.95,
        ... }
        >>> fit = econ.rolling_linear(x, [1, 4, 3, 8, 9, 8, 10, 13], spec)
        >>> fit.plot("market", ax=Figure().subplots()).get_ylabel()
        'Coefficient'
        """
        fit = self._obj
        if name not in fit.names:
            raise ValueError(f"Unknown coefficient {name!r}. Choose from {fit.names}")
        column = fit.names.index(name)
        periods = fit.end_periods
        estimates = [row[column] for row in fit.coefficients]
        lower = [row[column] for row in fit.lower]
        upper = [row[column] for row in fit.upper]
        ax = _axes(ax, title="Rolling coefficients", xlabel="Window end period", ylabel="Coefficient")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        _integer_ticks(ax)
        if len(periods) == 1:
            _intervals(ax, zip(periods, estimates, lower, upper, strict=True), fit.level, prefix=f"{name} · ")
            return ax
        has_interval = any(lo is not None for lo in lower)
        label = f"{name} · {fit.level * 100:g}% pointwise CI" if has_interval else name
        (line,) = ax.plot(periods, estimates, linewidth=1.6, label=label)
        if has_interval:
            ax.fill_between(
                periods,
                [v if v is not None else float("nan") for v in lower],
                [v if v is not None else float("nan") for v in upper],
                color=line.get_color(),
                alpha=0.18,
            )
        missing = [i for i, lo in enumerate(lower) if lo is None]
        if missing:
            ax.plot(
                [periods[i] for i in missing],
                [estimates[i] for i in missing],
                "x",
                color=line.get_color(),
                label=f"{name} · CI unavailable",
            )
        _legend(ax)
        return ax


class CorrelogramFitPlots(_ObjectPlots):
    """Display serial dependence at positive calendar lags with the Ljung–Box test.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"max_lag": 2, "fit_df": 0, "bandwidth": 1, "kernel": "bartlett", "demean": True}
    >>> fit = econ.correlogram([1, 2, 1, 2, 1, 2], spec)
    >>> len(fit.plot(kind="pacf", ax=Figure().subplots()).patches)
    2
    """

    __slots__ = ()
    _obj: CorrelogramFit

    def __call__(self, *, kind: Literal["acf", "pacf"] = "acf", ax: Axes | None = None) -> Axes:
        """Display serial dependence at positive calendar lags with the Ljung–Box test.

        Parameters
        ----------
        kind : {"acf", "pacf"}
            Use "acf" for autocorrelations (default) or "pacf" for
            partial autocorrelations. Both measures are dimensionless.
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Correlations at positive lags with observed pairs. Unsupported lags
            remain blank. The title reports the Ljung–Box p-value when available.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If kind is unknown or the correlations and pair counts differ in length.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> spec = {"max_lag": 2, "fit_df": 0, "bandwidth": 1, "kernel": "bartlett", "demean": True}
        >>> fit = econ.correlogram([1, 2, 1, 2, 1, 2], spec)
        >>> len(fit.plot(kind="pacf", ax=Figure().subplots()).patches)
        2
        """
        fit = self._obj
        if kind not in ("acf", "pacf"):
            raise ValueError("kind must be 'acf' or 'pacf'")
        p = fit.p_value
        test = f"Ljung-Box p = {p:.3g}" if p is not None else fit.unavailable or "Ljung-Box unavailable"
        ax = _axes(ax, title=f"{kind.upper()} · {test}", xlabel="Lag (periods)", ylabel="Correlation")
        pairs = zip((fit.acf if kind == "acf" else fit.pacf), fit.pair_counts, strict=True)
        supported = [(lag, value) for lag, (value, count) in enumerate(pairs) if lag and count]
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        ax.bar([lag for lag, _ in supported], [v for _, v in supported], width=0.6)
        ax.set_xlim(0.5, len(fit.acf if kind == "acf" else fit.pacf) - 0.5)
        _integer_ticks(ax)
        return ax


class DidFitPlots(_ObjectPlots):
    """Show difference-in-differences effects before and after staggered adoption.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> spec = {"entities": [0, 0, 1, 1], "periods": [1, 2, 1, 2], "level": 0.95}
    >>> fit = econ.did([0, 4, 1, 2], [False, True, False, False], spec)
    >>> fit.plot(ax=Figure().subplots()).get_ylabel()
    'Effect'
    """

    __slots__ = ()
    _obj: DidFit

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show difference-in-differences effects before and after staggered adoption.

        Parameters
        ----------
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Cohort-size-weighted contrasts in outcome units relative to the
            period before adoption (−1). Zero marks adoption. Crosses indicate
            unavailable pointwise intervals. Unsupported horizons remain blank.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> spec = {"entities": [0, 0, 1, 1], "periods": [1, 2, 1, 2], "level": 0.95}
        >>> fit = econ.did([0, 4, 1, 2], [False, True, False, False], spec)
        >>> fit.plot(ax=Figure().subplots()).get_ylabel()
        'Effect'
        """
        fit = self._obj
        ax = _axes(ax, title="Event study", xlabel="Periods from adoption (-1 reference)", ylabel="Effect")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        ax.axvline(0, color=_MUTED, linewidth=0.9, linestyle="--", label="Adoption")
        rows = (
            (
                event["event_time"],
                event["effect"]["estimate"],
                event["effect"].get("lower"),
                event["effect"].get("upper"),
            )
            for event in fit.events
        )
        _intervals(ax, rows, fit.level)
        _integer_ticks(ax)
        return ax


class IvFitPlots(_ObjectPlots):
    """Show second-stage coefficients and their instrumental-variable intervals.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("iv_fit.schema.json"))["examples"][0]
    >>> fit = econ.IvFit.from_json(json.dumps(record))
    >>> ax = Figure().subplots()
    >>> fit.plot(ax=ax) is ax
    True
    """

    __slots__ = ()
    _obj: IvFit

    def __call__(self, *, reference: float = 0.0, xlabel: str = "Estimate", ax: Axes | None = None) -> Axes:
        """Show second-stage coefficients and their instrumental-variable intervals.

        Parameters
        ----------
        reference : float
            Vertical reference in coefficient units. Defaults to zero.
        xlabel : str
            Label describing the coefficient scale. Defaults to "Estimate".
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Forest plot in fitted term order. Crosses mark estimates without
            pointwise confidence intervals.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If the term, estimate and interval counts differ.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> record = json.loads(econ.schema.get("iv_fit.schema.json"))["examples"][0]
        >>> fit = econ.IvFit.from_json(json.dumps(record))
        >>> ax = Figure().subplots()
        >>> fit.plot(ax=ax) is ax
        True
        """
        return _fitted_coefficients(self._obj.fit, "Instrumental-variable coefficients", reference, xlabel, ax)


class FeFitPlots(_ObjectPlots):
    """Show the slopes estimated after absorbing fixed effects.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("fe_fit.schema.json"))["examples"][0]
    >>> fit = econ.FeFit.from_json(json.dumps(record))
    >>> ax = Figure().subplots()
    >>> fit.plot(ax=ax) is ax
    True
    """

    __slots__ = ()
    _obj: FeFit

    def __call__(self, *, reference: float = 0.0, xlabel: str = "Estimate", ax: Axes | None = None) -> Axes:
        """Show the slopes estimated after absorbing fixed effects.

        Parameters
        ----------
        reference : float
            Vertical reference in coefficient units. Defaults to zero.
        xlabel : str
            Label describing the coefficient scale. Defaults to "Estimate".
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Forest plot in fitted term order. Crosses mark estimates without
            pointwise confidence intervals.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If the term, estimate and interval counts differ.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> record = json.loads(econ.schema.get("fe_fit.schema.json"))["examples"][0]
        >>> fit = econ.FeFit.from_json(json.dumps(record))
        >>> ax = Figure().subplots()
        >>> fit.plot(ax=ax) is ax
        True
        """
        return _fitted_coefficients(self._obj.fit, "Fixed-effects coefficients", reference, xlabel, ax)

    def residuals(self, *, entity: int | None = None, ax: Axes | None = None) -> Axes:
        """Inspect retained panel residuals at their original fiscal periods.

        Parameters
        ----------
        entity : int or None
            Retained entity code to inspect. Omit for a single scatter plot of all retained rows.
        ax : Axes or None
            Matplotlib panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Residuals in response units. Points are unconnected across gaps.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable. Install finstack-quant-py[plots].
        ValueError
            If no retained rows match or the residuals and panel keys differ
            in length.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> record = json.loads(econ.schema.get("fe_fit.schema.json"))["examples"][0]
        >>> fit = econ.FeFit.from_json(json.dumps(record))
        >>> ax = Figure().subplots()
        >>> fit.plot.residuals(entity=0, ax=ax) is ax
        True
        """
        fit = self._obj
        periods, residuals = [], []
        for code, period, residual in zip(fit.entities, fit.periods, fit.fit.residuals, strict=True):
            if entity is None or entity == code:
                periods.append(period)
                residuals.append(residual)
        if not periods:
            raise ValueError("No retained residuals for the requested entity selection.")
        ax = _axes(ax, title="Fixed-effects residuals", xlabel="Fiscal period", ylabel="Residual")
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        label = "All entities" if entity is None else f"Entity {entity}"
        ax.plot(periods, residuals, "o", label=label, alpha=0.6)
        _integer_ticks(ax)
        _legend(ax)
        return ax
