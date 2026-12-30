"""Inspect principal components, Markov regimes and conditional variance.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], {"names": ["A", "B"], "standardize": False, "components": 1})
>>> left, right = Figure().subplots(1, 2)
>>> _ = fit.plot(ax=left)
>>> _ = fit.plot.pca_loadings(ax=right)
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import _axes, _heatmap, _integer_ticks, _legend, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import VolatilityForecast
    from finstack_quant.econ import GarchFit, PcaFit, RegimeFit


class GarchFitPlots(_ObjectPlots):
    """Compare fitted conditional variance with optional future period estimates.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> fit = econ.GarchFit.from_json(json.dumps(json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0]))
    >>> forecast = econ.volatility_forecast(fit, {"horizon": 2, "seed": 42})
    >>> ax = fit.plot(forecast=forecast, ax=Figure().subplots())
    >>> ax.lines[1].get_xdata().tolist()
    [33, 34]
    """

    __slots__ = ()
    _obj: GarchFit

    def __call__(self, *, forecast: VolatilityForecast | None = None, ax: Axes | None = None) -> Axes:
        """Compare fitted conditional variance with optional future period estimates.

        Parameters
        ----------
        forecast : VolatilityForecast or None
            Optional ``econ.volatility_forecast`` result for the same fit. Horizon
            one follows the last observed period. Omit to show history alone.
            The plot checks path length but cannot check the source fit.
        ax : Axes or None
            Existing axes to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Single-period variances in squared input units by one-based period.
            The dashed path shows expected variances without annualization.
            Fitted values use full-sample initialization and parameter estimates.

        Raises:
        ------
        KeyError
            The forecast lacks ``variance``, ``spec`` or its nested ``horizon``.
        ValueError
            A variance path is empty or inconsistent with its period count.
        ModuleNotFoundError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> fit = econ.GarchFit.from_json(
        ...     json.dumps(json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0])
        ... )
        >>> forecast = econ.volatility_forecast(fit, {"horizon": 2, "seed": 42})
        >>> ax = fit.plot(forecast=forecast, ax=Figure().subplots())
        >>> ax.lines[1].get_xdata().tolist()
        [33, 34]
        """
        fit = self._obj
        n = fit.n_obs
        if not n or len(fit.variance) != n:
            raise ValueError("Expected one fitted variance per observation")
        future = forecast["variance"] if forecast is not None else []
        if forecast is not None and (not future or len(future) != forecast["spec"]["horizon"]):
            raise ValueError("Expected one forecast variance per future period")
        ax = _axes(ax, title="Conditional variance", xlabel="Period", ylabel="Variance (squared input units)")
        ax.plot(range(1, n + 1), fit.variance, label="Fitted")
        if future:
            ax.plot(
                range(n + 1, n + 1 + len(future)), future, linestyle="--", marker="o", markersize=3, label="Forecast"
            )
        _integer_ticks(ax)
        _legend(ax)
        return ax


class RegimeFitPlots(_ObjectPlots):
    """Track the filtered (and optional smoothed) probability of one Markov regime.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> fit = econ.RegimeFit.from_json(json.dumps(json.loads(econ.schema.get("regime_fit.schema.json"))["examples"][0]))
    >>> ax = fit.plot(smoothed=True, ax=Figure().subplots())
    >>> len(ax.lines)
    2
    """

    __slots__ = ()
    _obj: RegimeFit

    def __call__(self, *, smoothed: bool = False, ax: Axes | None = None) -> Axes:
        """Track the filtered (and optional smoothed) probability of one Markov regime.

        When state variances differ, plots the higher-variance state selected by
        ``fit.variances``. When state variances are equal, plots state 2
        (index 1) and labels the panel by state without claiming a high-variance
        regime. When ``fit.first > 0``, the observation axis begins at
        ``first + 1``.

        Parameters
        ----------
        smoothed : bool, default False
            Add the retrospective probability using all dates, including the
            holdout. The default filtered path uses measurements through each
            date, with model parameters estimated on the full training window.
        ax : Axes or None
            Existing axes to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            State probabilities on a zero-to-one scale with percentage ticks.
            Only observations at or beyond the training endpoint avoid using
            later data in the filtered estimate.

        Raises:
        ------
        ValueError
            The fit lacks two variances, the starting index is invalid, or a
            requested path lacks two probabilities per modeled date.
        ModuleNotFoundError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> fit = econ.RegimeFit.from_json(
        ...     json.dumps(json.loads(econ.schema.get("regime_fit.schema.json"))["examples"][0])
        ... )
        >>> ax = fit.plot(smoothed=True, ax=Figure().subplots())
        >>> len(ax.lines)
        2
        """
        fit = self._obj
        variances = fit.variances
        if len(variances) != 2:
            raise ValueError("Expected two regime variances")
        first = fit.first
        if isinstance(first, bool) or not isinstance(first, int) or first < 0:
            raise ValueError("Expected a non-negative integer start index")
        filtered = fit.filtered
        n = len(filtered)
        paths = [(filtered, "Filtered", "-")]
        if smoothed:
            paths.append((fit.smoothed, "Smoothed (retrospective)", "--"))
        if not n or any(len(path) != n or any(len(row) != 2 for row in path) for path, _, _ in paths):
            raise ValueError("Expected two state probabilities per observation")
        v0, v1 = variances
        scope = "frozen training fit" if fit.train_rows < first + n else "full-window fit"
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


class PcaFitPlots(_ObjectPlots):
    """Show each retained principal component's share of total variance.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> fit = econ.pca([[-2, 0], [2, 0], [0, -1], [0, 1]], {"names": ["A", "B"], "standardize": False, "components": 1})
    >>> ax = fit.plot(ax=Figure().subplots())
    >>> assert abs(ax.lines[0].get_ydata()[0] - 0.8) < 1e-12
    """

    __slots__ = ()
    _obj: PcaFit

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show each retained principal component's share of total variance.

        Parameters
        ----------
        ax : Axes or None
            Existing axes to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Scree plot in descending order with decimal shares labelled as percentages.
            The denominator is total variance after centering and any requested
            standardization. Retained shares can therefore sum to less than 100%.

        Raises:
        ------
        ValueError
            The fractions are empty or do not align with the retained component count.
        ModuleNotFoundError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> fit = econ.pca(
        ...     [[-2, 0], [2, 0], [0, -1], [0, 1]], {"names": ["A", "B"], "standardize": False, "components": 1}
        ... )
        >>> ax = fit.plot(ax=Figure().subplots())
        >>> assert abs(ax.lines[0].get_ydata()[0] - 0.8) < 1e-12
        """
        fit = self._obj
        n = fit.components
        shares = fit.explained_variance
        if not shares or len(shares) != n:
            raise ValueError("Expected one variance share per retained component")
        ax = _axes(ax, title="PCA scree plot", xlabel="Principal component", ylabel="Variance explained")
        ax.plot(range(1, n + 1), shares, marker="o")
        ax.set_ylim(bottom=0)
        _integer_ticks(ax)
        _percent(ax)
        return ax

    def pca_loadings(self, *, ax: Axes | None = None) -> Axes:
        """Map signed principal component loadings to the original series.

        Parameters
        ----------
        ax : Axes or None
            Existing axes to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Series-by-component heatmap with a fixed color scale from −1 to +1.
            Columns are orthonormal directions on the fitted scale. Rows follow
            the input series order even when the plot thins tick labels.

        Raises:
        ------
        ValueError
            Loadings are empty or misaligned with the series and component labels.
        ModuleNotFoundError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], {"names": ["A", "B"], "standardize": True, "components": 1})
        >>> ax = fit.plot.pca_loadings(ax=Figure().subplots())
        >>> ax.images[0].get_array().shape
        (2, 1)
        """
        fit = self._obj
        components = [f"PC{i}" for i in range(1, fit.components + 1)]
        ax = _axes(ax, title="Principal component loadings", xlabel="Component", ylabel="Series")
        return _heatmap(ax, fit.loadings, components, fit.names, limit=1.0, fmt="z.2f")
