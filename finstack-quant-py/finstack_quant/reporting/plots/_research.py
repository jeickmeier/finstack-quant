"""Diagnostics for out-of-sample risk, characteristic sorts and hedged spreads.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> from finstack_quant.reporting import plots
>>> spec = {"periods": [1, 2, 3, 4], "confidence": 0.95, "window": 2, "model": "historical"}
>>> replay = econ.risk_replay([0.01, -0.03, 0.02, -0.05], spec)
>>> ax = Figure().subplots()
>>> plots.var_backtest(replay, ax=ax) is ax
True
"""

from __future__ import annotations

from math import nan
from typing import TYPE_CHECKING, Literal

from finstack_quant.reporting.theme import INSTITUTIONAL

from ._style import _axes, _integer_ticks, _intervals, _legend, _percent

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant._wire.econ import DateMean, RiskReplay, SignalDelay, SignalStudy, SpreadStudy


def var_backtest(replay: RiskReplay, *, currency: str | None = None, ax: Axes | None = None) -> Axes:
    """Compare realized outcomes to one-period lower-tail VaR and expected shortfall.

    Parameters
    ----------
    replay : RiskReplay
        Complete output of econ.risk_replay, including failed forecasts. Crosses
        show unscored dates. The engine marks a breach only below signed VaR.
    currency : str or None
        Currency label for P&L data, for example "USD". Omit for decimal
        returns shown as percentages. No sign change or FX conversion is applied.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Observations and frozen forecasts at their original period ordinals.
        A failed forecast breaks both forecast lines.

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
    >>> from finstack_quant.reporting import plots
    >>> settings = {"periods": list(range(5)), "window": 2, "confidence": 0.95, "model": "historical"}
    >>> result = econ.risk_replay([5, -3, 2, -8, 3], settings)
    >>> plots.var_backtest(result, currency="USD", ax=Figure().subplots()).get_ylabel()
    'P&L (USD)'
    """
    rows = replay["forecasts"]
    if not rows:
        raise ValueError("A risk replay needs at least one forecast period.")
    test = replay.get("backtest")
    title = (
        "No matched forecasts"
        if test is None
        else f"{test['spec']['confidence'] * 100:g}% VaR · {test['breaches']} of {test['n_obs']} below VaR"
    )
    ax = _axes(ax, title=title, xlabel="Target period", ylabel="Return" if currency is None else f"P&L ({currency})")
    periods = [row["period"] for row in rows]
    actual = [row["actual"] for row in rows]
    ax.axhline(0, color="0.5", linewidth=0.8)
    ax.plot(periods, actual, ".-", color="0.55", linewidth=0.85, label="Realized")
    for key, label, style in (("var", "VaR", "-"), ("es", "ES", "--")):
        values = [row.get(key) for row in rows]
        if any(value is not None for value in values):
            ax.plot(periods, [nan if v is None else v for v in values], style, marker=".", markersize=3, label=label)
    for label, selected, marker, color in (
        ("Breach", [r for r in rows if r.get("breached")], "o", INSTITUTIONAL.neg),
        ("Unscored", [r for r in rows if r.get("failure")], "x", INSTITUTIONAL.ink),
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


def _profile(study: SignalStudy, delay: int) -> SignalDelay:
    for profile in study["delays"]:
        if profile["delay"] == delay:
            return profile
    raise ValueError(f"Delay {delay} is absent. Available delays: {[p['delay'] for p in study['delays']]}")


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
        (pos, mean, summary.get("lower"), summary.get("upper"))
        for pos, summary in data
        if (mean := summary.get("mean")) is not None
    ]
    if not present:
        raise ValueError("The requested signal has no supported dates.")
    ax = _axes(ax, title=title, xlabel=xlabel, ylabel=ylabel)
    for pos, summary in data:
        if summary.get("mean") is None:
            ax.update_datalim([(pos, 0)])
            ax.text(pos, 0, "N/A", ha="center", va="bottom", fontsize=8)
    ax.axhline(0, color="0.5", linewidth=0.9)
    if bars:
        ax.bar([p[0] for p in present], [p[1] for p in present], width=0.65, color=INSTITUTIONAL.secondary, alpha=0.35)
    _intervals(ax, present, level)
    ax.margins(y=0.16)
    return ax


def signal_decay(
    study: SignalStudy, *, metric: Literal["ic", "rank_ic", "spread"] = "ic", ax: Axes | None = None
) -> Axes:
    """Show how the mean predictive relationship varies with execution delay.

    Parameters
    ----------
    study : SignalStudy
        Result of econ.signal_study at a fixed holding horizon in periods.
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
    >>> from finstack_quant.reporting import plots
    >>> study = json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0]
    >>> plots.signal_decay(study, metric="rank_ic", ax=Figure().subplots()).get_ylabel()
    'Mean rank IC'
    """
    labels = {"ic": "Mean IC", "rank_ic": "Mean rank IC", "spread": "Mean high-minus-low return"}
    if metric not in labels:
        raise ValueError("Choose ic, rank_ic or spread.")
    title = f"Signal decay · {study['spec']['signal']} · {study['horizon']}-period horizon"
    data = [(d["delay"], d[metric]) for d in study["delays"]]
    ax = _estimates(
        ax, data, study["spec"]["level"], title=title, xlabel="Execution delay (periods)", ylabel=labels[metric]
    )
    if len(data) <= 12:
        ax.set_xticks([d[0] for d in data])
    else:
        _integer_ticks(ax)
    if metric == "spread":
        _percent(ax)
    return ax


def quantile_returns(study: SignalStudy, *, delay: int = 0, ax: Axes | None = None) -> Axes:
    """Plot mean holding-period returns by signal quantile with pointwise intervals.

    Parameters
    ----------
    study : SignalStudy
        Output of econ.signal_study. Quantiles run from the lowest scores
        to the highest, with equally weighted securities within each group.
    delay : int
        Execution delay in periods to display. Zero selects immediate entry.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Unannualized quantile returns with HAC limits shown as percentages.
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
    >>> from finstack_quant.reporting import plots
    >>> study = json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0]
    >>> len(plots.quantile_returns(study, ax=Figure().subplots()).patches)
    2
    """
    profile = _profile(study, delay)
    data = list(enumerate(profile["quantiles"], 1))
    ax = _estimates(
        ax,
        data,
        study["spec"]["level"],
        title=f"Quantile returns · {study['spec']['signal']} · delay {delay}",
        xlabel="Signal quantile (low to high)",
        ylabel=f"Mean {study['horizon']}-period return",
        bars=True,
    )
    if len(data) <= 12:
        ax.set_xticks([i for i, _ in data], labels=[f"Q{i}" for i, _ in data])
    else:
        _integer_ticks(ax)
    _percent(ax)
    return ax


def information_coefficient(study: SignalStudy, *, delay: int = 0, ax: Axes | None = None) -> Axes:
    """Compare cross-sectional Pearson and rank information coefficients over time.

    Parameters
    ----------
    study : SignalStudy
        Result of econ.signal_study with a record per decision date.
        Missing estimates interrupt the corresponding line.
    delay : int
        Execution delay in periods, default zero for immediate entry.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Both dimensionless correlation paths on the decision-period axis.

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
    >>> from finstack_quant.reporting import plots
    >>> study = json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0]
    >>> plots.information_coefficient(study, ax=Figure().subplots()).get_xlabel()
    'Decision period'
    """
    dates = _profile(study, delay)["dates"]
    if not any(d.get("ic") is not None or d.get("rank_ic") is not None for d in dates):
        raise ValueError("No information coefficients available at this delay.")
    ax = _axes(
        ax,
        title=f"Signal IC · {study['spec']['signal']} · delay {delay}",
        xlabel="Decision period",
        ylabel="Information coefficient",
    )
    ax.axhline(0, color="0.5", linewidth=0.9)
    for key, label, style in (("ic", "Pearson", ".-"), ("rank_ic", "Rank", ".--")):
        values = [d.get(key) for d in dates]
        ax.plot([d["period"] for d in dates], [nan if v is None else v for v in values], style, label=label)
    _integer_ticks(ax)
    _legend(ax)
    return ax


def spread_history(study: SpreadStudy, *, unit: str = "Spread", ax: Axes | None = None) -> Axes:
    """Compare training and holdout spreads with the in-sample mean held fixed.

    Parameters
    ----------
    study : SpreadStudy
        Result of econ.spread_study, including training and holdout values
        from the same frozen hedge and period ordinals.
    unit : str
        Label for the spread in its input units, such as "Spread (bp)".
        Defaults to "Spread" and never rescales observations.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Separate paths around the training cutoff and the frozen mean.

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
    >>> from finstack_quant.reporting import plots
    >>> study = json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0]
    >>> plots.spread_history(study, unit="bp", ax=Figure().subplots()).get_ylabel()
    'bp'
    """
    spec = study["spec"]
    periods = spec["periods"]
    split = len(study["training_spread"])
    ax = _axes(ax, title="Hedged spread", xlabel="Period", ylabel=unit)
    ax.plot(periods[:split], study["training_spread"], label="Training")
    ax.plot(periods[split:], study["holdout_spread"], label="Holdout")
    ax.axvline(spec["train_end"] + 0.5, linestyle=":", linewidth=1, color="0.5")
    ax.axhline(study["training_mean"], linestyle="--", linewidth=1, color="0.4", label="Training mean")
    _integer_ticks(ax)
    _legend(ax)
    return ax


def spread_zscore(study: SpreadStudy, *, ax: Axes | None = None) -> Axes:
    """Plot out-of-sample spread deviations on the frozen training scale.

    Parameters
    ----------
    study : SpreadStudy
        Output of econ.spread_study containing the holdout z-scores.
        Each score uses the training mean and standard deviation.
    ax : Axes or None
        Destination axes. Omit for a new figure.

    Returns:
    -------
    Axes
        Holdout scores with descriptive zero and ±2 standard deviation guides.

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
    >>> from finstack_quant.reporting import plots
    >>> study = json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0]
    >>> plots.spread_zscore(study, ax=Figure().subplots()).get_xlabel()
    'Holdout period'
    """
    periods = study["spec"]["periods"][len(study["training_spread"]) :]
    ax = _axes(ax, title="Holdout spread · frozen training scale", xlabel="Holdout period", ylabel="Z-score")
    ax.plot(periods, study["holdout_z_scores"])
    ax.axhline(0, color="0.5", linewidth=0.9)
    for level in (-2, 2):
        ax.axhline(level, linestyle="--", color="0.5", linewidth=0.85)
    _integer_ticks(ax)
    return ax
