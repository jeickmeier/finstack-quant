"""Inspect principal components, Markov regimes and conditional variance.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> from finstack_quant.reporting import plots
>>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], {"names": ["A", "B"], "standardize": False, "components": 1})
>>> left, right = Figure().subplots(1, 2)
>>> _ = plots.pca_scree(fit, ax=left)
>>> _ = plots.pca_loadings(fit, ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._style import _axes, _heatmap, _integer_ticks, _legend, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import GarchFit, PcaFit, RegimeFit, VolatilityForecast


def pca_scree(fit: PcaFit, *, ax: Axes | None = None) -> Axes:
    """Show each retained principal component's share of total variance.

    Parameters
    ----------
    fit : PcaFit
        Result of ``econ.pca``. Fractions refer to all transformed training
        variance, including variance outside the retained components.
    ax : Axes or None
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        Scree plot in descending order with decimal shares labelled as percentages.

    Raises:
    ------
    KeyError
        The mapping lacks component counts or explained variance.
    ValueError
        The fractions do not align with the retained component count.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import plots
    >>> fit = econ.pca([[-2, 0], [2, 0], [0, -1], [0, 1]], {"names": ["A", "B"], "standardize": False, "components": 1})
    >>> ax = plots.pca_scree(fit, ax=Figure().subplots())
    >>> assert abs(ax.lines[0].get_ydata()[0] - 0.8) < 1e-12
    """
    n = fit["components"]
    shares = fit["explained_variance"]
    if not shares or len(shares) != n:
        raise ValueError("Expected one variance share per retained component")
    ax = _axes(ax, title="PCA scree plot", xlabel="Principal component", ylabel="Variance explained")
    ax.plot(range(1, n + 1), shares, marker="o")
    ax.set_ylim(bottom=0)
    _integer_ticks(ax)
    _percent(ax)
    return ax


def pca_loadings(fit: PcaFit, *, ax: Axes | None = None) -> Axes:
    """Map signed principal component loadings to the original series.

    Parameters
    ----------
    fit : PcaFit
        Output of ``econ.pca`` with orthonormal directions in training column
        order. Each column retains the fitted component's sign and scale.
    ax : Axes or None
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        Series-by-component heatmap with a fixed color scale from −1 to +1.

    Raises:
    ------
    KeyError
        The mapping lacks names, component count or loadings.
    ValueError
        Loadings are empty or misaligned with the series and component labels.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import plots
    >>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], {"names": ["A", "B"], "standardize": True, "components": 1})
    >>> ax = plots.pca_loadings(fit, ax=Figure().subplots())
    >>> ax.images[0].get_array().shape
    (2, 1)
    """
    components = [f"PC{i}" for i in range(1, fit["components"] + 1)]
    ax = _axes(ax, title="Principal component loadings", xlabel="Component", ylabel="Series")
    return _heatmap(ax, fit["loadings"], components, fit["names"], limit=1.0, fmt="z.2f")


def regime_probability(fit: RegimeFit, *, smoothed: bool = False, ax: Axes | None = None) -> Axes:
    """Track the filtered (and optional smoothed) probability of one Markov regime.

    When state variances differ, plots the higher-variance state selected by
    ``fit["variances"]``. When state variances are equal, plots state 2
    (index 1) and labels the panel by state without claiming a high-variance
    regime. When ``fit["first"] > 0``, the observation axis begins at
    ``first + 1``.

    Parameters
    ----------
    fit : RegimeFit
        Result of ``econ.regime`` ordered by increasing conditional mean.
        ``filtered`` uses parameters frozen at ``fit["train_rows"]``, while
        ``smoothed`` conditions retrospectively on the entire supplied path
        including any holdout rows.
    smoothed : bool, default False
        Also show the retrospective estimate using future observations.
    ax : Axes or None
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        State probabilities plotted against one-based modeled observation index.

    Raises:
    ------
    KeyError
        The mapping lacks state variances, ``first``, ``train_rows``, or a requested path.
    ValueError
        Variances or probability paths are empty, malformed, or misaligned.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import plots
    >>> fit = json.loads(econ.schema.get("regime_fit.schema.json"))["examples"][0]
    >>> ax = plots.regime_probability(fit, smoothed=True, ax=Figure().subplots())
    >>> len(ax.lines)
    2
    """
    variances = fit["variances"]
    if len(variances) != 2:
        raise ValueError("Expected two regime variances")
    first = fit["first"]
    if isinstance(first, bool) or not isinstance(first, int) or first < 0:
        raise ValueError("Expected a non-negative integer start index")
    filtered = fit["filtered"]
    n = len(filtered)
    paths = [(filtered, "Filtered", "-")]
    if smoothed:
        paths.append((fit["smoothed"], "Smoothed (retrospective)", "--"))
    if not n or any(len(path) != n or any(len(row) != 2 for row in path) for path, _, _ in paths):
        raise ValueError("Expected two state probabilities per observation")
    v0, v1 = variances
    scope = "frozen training fit" if fit["train_rows"] < first + n else "full-window fit"
    if v0 != v1:
        state = 1 if v1 > v0 else 0
        title = f"High-variance regime · {scope}"
    else:
        state = 1
        title = f"State 2 regime · {scope}"
    x_axis = range(first + 1, first + 1 + n)
    ax = _axes(ax, title=title, xlabel="Observation", ylabel="Probability")
    for path, label, style in paths:
        ax.plot(x_axis, [row[state] for row in path], linestyle=style, label=label)
    ax.set_ylim(0, 1)
    _integer_ticks(ax)
    _percent(ax)
    _legend(ax)
    return ax


def conditional_variance(fit: GarchFit, *, forecast: VolatilityForecast | None = None, ax: Axes | None = None) -> Axes:
    """Compare fitted conditional variance with optional future period estimates.

    Parameters
    ----------
    fit : GarchFit
        Result of ``econ.garch`` including the initialization row. GARCH and
        EGARCH variances are unannualized, in squared input units.
    forecast : VolatilityForecast or None
        Optional ``econ.volatility_forecast`` result for the same fit. Horizon
        one follows the last observed period. Omit to show history alone.
    ax : Axes or None
        Existing axes to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        Single-period variances by one-based period, with forecasts dashed.

    Raises:
    ------
    KeyError
        A mapping lacks variances, observation count or forecast horizon.
    ValueError
        A variance path is empty or inconsistent with its period count.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import plots
    >>> fit = json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0]
    >>> forecast = econ.volatility_forecast(fit, {"horizon": 2, "seed": 42})
    >>> ax = plots.conditional_variance(fit, forecast=forecast, ax=Figure().subplots())
    >>> ax.lines[1].get_xdata().tolist()
    [33, 34]
    """
    n = fit["n_obs"]
    if not n or len(fit["variance"]) != n:
        raise ValueError("Expected one fitted variance per observation")
    future = forecast["variance"] if forecast is not None else []
    if forecast is not None and (not future or len(future) != forecast["spec"]["horizon"]):
        raise ValueError("Expected one forecast variance per future period")
    ax = _axes(ax, title="Conditional variance", xlabel="Period", ylabel="Variance (squared input units)")
    ax.plot(range(1, n + 1), fit["variance"], label="Fitted")
    if future:
        ax.plot(range(n + 1, n + 1 + len(future)), future, linestyle="--", marker="o", markersize=3, label="Forecast")
    _integer_ticks(ax)
    _legend(ax)
    return ax
