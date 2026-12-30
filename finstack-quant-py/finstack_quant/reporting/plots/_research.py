"""Diagnostics for out-of-sample risk, characteristic sorts and hedged spreads.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> spec = {"periods": [1, 2, 3, 4], "confidence": 0.95, "window": 2, "model": "historical"}
>>> replay = econ.risk_replay([0.01, -0.03, 0.02, -0.05], spec)
>>> ax = Figure().subplots()
>>> replay.plot(ax=ax) is ax
True
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _ADVERSE, _INK, _MUTED, _SECONDARY, _axes, _integer_ticks, _intervals, _legend, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import DateMean, SignalDelay
    from finstack_quant.econ import RiskReplay, SignalStudy, SpreadStudy


def _profile(study: SignalStudy, delay: int) -> SignalDelay:
    for profile in study.delays:
        if profile["delay"] == delay:
            return profile
    raise ValueError(f"Delay {delay} is absent. Available delays: {[p['delay'] for p in study.delays]}")


def _estimates(
    ax: Axes | None,
    data: list[tuple[int, DateMean]],
    level: float,
    *,
    title: str,
    xlabel: str,
    ylabel: str,
    bars: bool = False,
) -> Axes:
    """Mark missing means separately from unavailable confidence bounds."""
    present = [
        (pos, mean, summary["lower"], summary["upper"])
        for pos, summary in data
        if (mean := summary["mean"]) is not None
    ]
    if not present:
        raise ValueError("The requested signal has no supported dates.")
    ax = _axes(ax, title=title, xlabel=xlabel, ylabel=ylabel)
    for pos, summary in data:
        if summary["mean"] is None:
            ax.update_datalim([(pos, 0)])
            ax.text(pos, 0, "N/A", ha="center", va="bottom", fontsize=8, color=_INK)
    ax.axhline(0, color=_MUTED, linewidth=0.9)
    if bars:
        ax.bar([p[0] for p in present], [p[1] for p in present], width=0.65, color=_SECONDARY, alpha=0.35)
    _intervals(ax, present, level)
    ax.margins(y=0.16)
    return ax


class SignalStudyPlots(_ObjectPlots):
    """Compare cross-sectional Pearson and rank information coefficients over time.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> study = econ.SignalStudy.from_json(
    ...     json.dumps(json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0])
    ... )
    >>> study.plot(ax=Figure().subplots()).get_xlabel()
    'Decision period'
    """

    __slots__ = ()
    _obj: SignalStudy

    def __call__(self, *, delay: int = 0, ax: Axes | None = None) -> Axes:
        """Compare cross-sectional Pearson and rank information coefficients over time.

        Parameters
        ----------
        delay : int
            Entry delay in periods from the study's fitted delays. The default
            zero requests immediate entry and must be present in the study.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Both dimensionless correlation paths on the decision-period axis.
            A missing estimate breaks that correlation's line at the affected date.

        Raises:
        ------
        ValueError
            If the delay is absent or neither correlation has an estimate.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> study = econ.SignalStudy.from_json(
        ...     json.dumps(json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0])
        ... )
        >>> study.plot(ax=Figure().subplots()).get_xlabel()
        'Decision period'
        """
        study = self._obj
        dates = _profile(study, delay)["dates"]
        if not any(d.get("ic") is not None or d.get("rank_ic") is not None for d in dates):
            raise ValueError("No information coefficients available at this delay.")
        ax = _axes(
            ax,
            title=f"Signal IC · {study.spec['signal']} · delay {delay}",
            xlabel="Decision period",
            ylabel="Information coefficient",
        )
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        for key, label, style in (("ic", "Pearson", ".-"), ("rank_ic", "Rank", ".--")):
            values = [d.get(key) for d in dates]
            ax.plot([d["period"] for d in dates], [nan if v is None else v for v in values], style, label=label)
        _integer_ticks(ax)
        _legend(ax)
        return ax

    def quantile_returns(self, *, delay: int = 0, ax: Axes | None = None) -> Axes:
        """Plot mean holding-period returns by signal quantile with pointwise intervals.

        Parameters
        ----------
        delay : int
            Entry delay in periods from the study's fitted delays. The default
            zero requests immediate entry and must be present in the study.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Unannualized holding-period returns by signal bin from low to high.
            Decimal means and pointwise HAC limits use percentage ticks.
            Unsupported means are marked N/A and missing intervals with crosses.

        Raises:
        ------
        ValueError
            If the delay was not studied or no mean is available.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> study = econ.SignalStudy.from_json(
        ...     json.dumps(json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0])
        ... )
        >>> len(study.plot.quantile_returns(ax=Figure().subplots()).patches)
        2
        """
        study = self._obj
        profile = _profile(study, delay)
        data = list(enumerate(profile["quantiles"], 1))
        ax = _estimates(
            ax,
            data,
            study.spec["level"],
            title=f"Quantile returns · {study.spec['signal']} · delay {delay}",
            xlabel="Signal quantile (low to high)",
            ylabel=f"Mean {study.horizon}-period return",
            bars=True,
        )
        if len(data) <= 12:
            ax.set_xticks([i for i, _ in data], labels=[f"Q{i}" for i, _ in data])
        else:
            _integer_ticks(ax)
        _percent(ax)
        return ax

    def signal_decay(self, *, metric: Literal["ic", "rank_ic", "spread"] = "ic", ax: Axes | None = None) -> Axes:
        """Show how the mean predictive relationship varies with execution delay.

        Parameters
        ----------
        metric : str
            "ic" (default) selects Pearson information coefficients, "rank_ic"
            selects rank correlations and "spread" selects high-minus-low
            decimal returns. Each point uses that delay's supported decision dates.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Means with pointwise HAC intervals. Crosses indicate missing
            intervals. N/A marks delays with no supported dates.

        Raises:
        ------
        ValueError
            If the metric is unknown or no estimate is available.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> study = econ.SignalStudy.from_json(
        ...     json.dumps(json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0])
        ... )
        >>> study.plot.signal_decay(metric="rank_ic", ax=Figure().subplots()).get_ylabel()
        'Mean rank IC'
        """
        study = self._obj
        labels = {"ic": "Mean IC", "rank_ic": "Mean rank IC", "spread": "Mean high-minus-low return"}
        if metric not in labels:
            raise ValueError("Choose ic, rank_ic or spread.")
        title = f"Signal decay · {study.spec['signal']} · {study.horizon}-period horizon"
        data = [(d["delay"], d[metric]) for d in study.delays]
        ax = _estimates(
            ax, data, study.spec["level"], title=title, xlabel="Execution delay (periods)", ylabel=labels[metric]
        )
        if len(data) <= 12:
            ax.set_xticks([d[0] for d in data])
        else:
            _integer_ticks(ax)
        if metric == "spread":
            _percent(ax)
        return ax


class SpreadStudyPlots(_ObjectPlots):
    """Compare training and holdout spreads with the in-sample mean held fixed.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> study = econ.SpreadStudy.from_json(
    ...     json.dumps(json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0])
    ... )
    >>> study.plot(unit="bp", ax=Figure().subplots()).get_ylabel()
    'bp'
    """

    __slots__ = ()
    _obj: SpreadStudy

    def __call__(self, *, unit: str = "Spread", ax: Axes | None = None) -> Axes:
        """Compare training and holdout spreads with the in-sample mean held fixed.

        Parameters
        ----------
        unit : str
            Label for the spread in its input units, such as "Spread (bp)".
            Defaults to "Spread" and never rescales observations.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Spread levels under one fixed hedge vector. A vertical guide follows
            the last training period. The dashed line is the training mean.

        Raises:
        ------
        ValueError
            If the spread arrays are misaligned with period ordinals.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> study = econ.SpreadStudy.from_json(
        ...     json.dumps(json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0])
        ... )
        >>> study.plot(unit="bp", ax=Figure().subplots()).get_ylabel()
        'bp'
        """
        study = self._obj
        spec = study.spec
        periods = spec["periods"]
        split = len(study.training_spread)
        ax = _axes(ax, title="Hedged spread", xlabel="Period", ylabel=unit)
        ax.plot(periods[:split], study.training_spread, label="Training")
        ax.plot(periods[split:], study.holdout_spread, label="Holdout")
        ax.axvline(spec["train_end"] + 0.5, linestyle=":", linewidth=1, color=_MUTED)
        ax.axhline(study.training_mean, linestyle="--", linewidth=1, color=_MUTED, label="Training mean")
        _integer_ticks(ax)
        _legend(ax)
        return ax

    def spread_zscore(self, *, ax: Axes | None = None) -> Axes:
        """Plot out-of-sample spread deviations on the frozen training scale.

        Parameters
        ----------
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Holdout deviations from the training mean in units of the training
            population standard deviation. The zero and ±2 guides are descriptive.

        Raises:
        ------
        ValueError
            If scores are misaligned with the holdout period ordinals.
        ModuleNotFoundError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> study = econ.SpreadStudy.from_json(
        ...     json.dumps(json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0])
        ... )
        >>> study.plot.spread_zscore(ax=Figure().subplots()).get_xlabel()
        'Holdout period'
        """
        study = self._obj
        periods = study.spec["periods"][len(study.training_spread) :]
        ax = _axes(ax, title="Holdout spread · frozen training scale", xlabel="Holdout period", ylabel="Z-score")
        ax.plot(periods, study.holdout_z_scores)
        ax.axhline(0, color=_MUTED, linewidth=0.9)
        for level in (-2, 2):
            ax.axhline(level, linestyle="--", color=_MUTED, linewidth=0.85)
        _integer_ticks(ax)
        return ax


class RiskReplayPlots(_ObjectPlots):
    """Compare realized outcomes to one-period lower-tail VaR and expected shortfall.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import econ
    >>> settings = {"periods": list(range(5)), "window": 2, "confidence": 0.95, "model": "historical"}
    >>> result = econ.risk_replay([5, -3, 2, -8, 3], settings)
    >>> result.plot(currency="USD", ax=Figure().subplots()).get_ylabel()
    'P&L (USD)'
    """

    __slots__ = ()
    _obj: RiskReplay

    def __call__(self, *, currency: str | None = None, ax: Axes | None = None) -> Axes:
        """Compare realized outcomes to one-period lower-tail VaR and expected shortfall.

        Parameters
        ----------
        currency : str or None
            Currency label for P&L data, for example "USD". Omit for decimal
            returns shown as percentages. No sign change or FX conversion is applied.
        ax : Axes or None
            Destination axes. Omit for a new figure.

        Returns:
        -------
        Axes
            Observations and signed forecasts by target period. Breaches mark
            realizations strictly below VaR. A cross marks an unscored outcome
            and breaks forecast lines. The ES line appears only when supplied
            or estimated for at least one target.

        Raises:
        ------
        ModuleNotFoundError
            If Matplotlib is unavailable.
        ValueError
            If the replay has no scheduled outcomes.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import econ
        >>> settings = {"periods": list(range(5)), "window": 2, "confidence": 0.95, "model": "historical"}
        >>> result = econ.risk_replay([5, -3, 2, -8, 3], settings)
        >>> result.plot(currency="USD", ax=Figure().subplots()).get_ylabel()
        'P&L (USD)'
        """
        replay = self._obj
        rows = replay.forecasts
        if not rows:
            raise ValueError("A risk replay needs at least one forecast period.")
        test = replay.backtest
        title = (
            "No matched forecasts"
            if test is None
            else f"{test['spec']['confidence'] * 100:g}% VaR · {test['breaches']} of {test['n_obs']} below VaR"
        )
        ax = _axes(
            ax, title=title, xlabel="Target period", ylabel="Return" if currency is None else f"P&L ({currency})"
        )
        periods = [row["period"] for row in rows]
        actual = [row["actual"] for row in rows]
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        ax.plot(periods, actual, ".-", color=_MUTED, linewidth=0.85, label="Realized")
        for key, label, style in (("var", "VaR", "-"), ("es", "ES", "--")):
            values = [row.get(key) for row in rows]
            if any(value is not None for value in values):
                ax.plot(
                    periods, [nan if v is None else v for v in values], style, marker=".", markersize=3, label=label
                )
        for label, selected, marker, color in (
            ("Breach", [r for r in rows if r.get("breached")], "o", _ADVERSE),
            ("Unscored", [r for r in rows if r.get("failure")], "x", _INK),
        ):
            if selected:
                ax.scatter(
                    [r["period"] for r in selected],
                    [r["actual"] for r in selected],
                    marker=marker,
                    color=color,
                    s=32,
                    zorder=4,
                    label=label,
                )
        if currency is None:
            _percent(ax)
        _integer_ticks(ax)
        _legend(ax)
        return ax
