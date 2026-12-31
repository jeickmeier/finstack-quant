"""Pricing lattices, exercise decisions and delta-quoted FX smiles.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import FxDeltaVolSurface
>>> quotes = FxDeltaVolSurface("FX", "EUR/USD", [1.0], [0.09], [-0.01], [0.002])
>>> _ = quotes.plot(ax=Figure().subplots())
"""

from __future__ import annotations

from collections import Counter, defaultdict
from math import nan
from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import (
    _COBALT,
    _INK,
    _MUTED,
    _SECONDARY,
    _axes,
    _integer_ticks,
    _legend,
    _percent,
)

if TYPE_CHECKING:
    from collections.abc import Sequence
    from typing import Any

    from matplotlib.axes import Axes

    from finstack_quant.core.market_data import FxDeltaVolSurface
    from finstack_quant.models.capture import TreeDataset


def _tree_state(nodes: list[dict[str, Any]]) -> tuple[str, str]:
    """Use a quoted state when available throughout the window, else the original index."""
    for field, label in (("spot", "Underlying price"), ("short_rate", "Short rate")):
        if all(row[field] is not None for row in nodes):
            return field, label
    return "index", "Node index"


def _tree_units(tree: TreeDataset) -> str:
    return " · ".join(part.replace("_", " ") for part in (tree.currency, tree.basis) if part) or "native units"


def _decision_color(decision: str | None) -> str:
    if not decision or decision == "maturity":
        return _INK
    if decision == "hold":
        return _SECONDARY
    return _MUTED if decision in {"exercise", "exercise_cum", "call"} else _COBALT


def _action(decision: str | None) -> bool:
    """Exercise, call, put or conversion: a decision other than holding or maturing."""
    return decision not in (None, "hold", "maturity")


def _tree_amount(value: float) -> str:
    """Currency units to the cent with thousands separators; four decimals below one unit."""
    return f"{value:z,.2f}" if abs(value) >= 1 else f"{value:z.4f}"


def _tree_label(row: dict[str, Any], state: str) -> str:
    if state == "spot":
        label = f"S {_tree_amount(row[state])}"
    elif state == "short_rate":
        label = f"r {row[state]:.2%}"
    else:
        label = f"Node {row[state]}"
    if row["value"] is not None:
        label += f"\nV {_tree_amount(row['value'])}"
    if row["decision"]:
        label += "\n" + row["decision"].replace("_", " ").capitalize()
    return label


class TreeDatasetPlots(_ObjectPlots):
    """Charts of a ``TreeDataset``, reached as ``tree.plot``.

    ``tree.plot()`` draws the captured lattice with its branches and decisions, and
    ``tree.plot.exercise_values(step=...)`` compares continuing with exercising at
    one step.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.capture import TreeDataset
    >>> node = dict(step=0, index=0, time=0.0, value=7.5, spot=100.0, decision="hold")
    >>> tree = TreeDataset.from_json(
    ...     json.dumps(
    ...         dict(
    ...             model="binomial",
    ...             total_steps=3,
    ...             start_step=0,
    ...             end_step=0,
    ...             truncated=True,
    ...             root_value=7.5,
    ...             nodes=[node],
    ...             edges=[],
    ...         )
    ...     )
    ... )
    >>> ax = tree.plot(ax=Figure().subplots())
    >>> "Hold" in ax.texts[0].get_text()
    True
    """

    __slots__ = ()
    _obj: TreeDataset

    def __call__(
        self, *, annotate: bool | None = None, probabilities: bool | None = None, ax: Axes | None = None
    ) -> Axes:
        """Draw the captured pricing lattice with its conditional branches and exercise decisions.

        Each visible level uses its original zero-based step. Branches follow the
        recorded parent and child keys, including model transitions after an exercise
        decision.

        Parameters
        ----------
        annotate : bool or None
            Label nodes with spot (S), annualized short rate (r) or index,
            propagated value (V) when available, and recorded decision. Spot
            and value read to two decimals with thousands separators, or four
            decimals below one unit, never in scientific notation. None
            labels compact windows of up to five levels and five nodes per level.
            False uses markers keyed by decision for larger trees, with larger
            markers for actions (exercise, call, put, conversion). When actions
            occur on at most half of the steps, such as an issuer's call dates,
            their markers are large and a dotted guide marks each such step.
        probabilities : bool or None
            Print each conditional transition probability before discounting.
            None labels annotated trees of up to four levels with at most
            two branches per parent and distinct midpoints. True forces
            labels even on crowded branches.
        ax : Axes or None
            Existing axes or None for a new figure.

        Returns:
        -------
        Axes
            Node values use the kernel's reported price basis before any
            position scaling. A truncated window retains its actual end step,
            which can precede expiry. Spot is ex-dividend on dividend dates.

        Raises:
        ------
        ValueError
            If node or transition data cannot be exported from the capture.
        ImportError
            If Matplotlib is unavailable.
        """
        tree = self._obj
        from matplotlib.collections import LineCollection

        nodes = tree.nodes_table().to_records()
        state, ylabel = _tree_state(nodes)
        locations = {(row["step"], row["index"]): (row["step"], row[state]) for row in nodes}
        grouped: dict[str | None, list[tuple[int, float]]] = defaultdict(list)
        widths = Counter(row["step"] for row in nodes)
        for row in nodes:
            grouped[row["decision"]].append((row["step"], row[state]))
        if annotate is None:
            annotate = len(widths) <= 5 and max(widths.values()) <= 5
        model = tree.model.replace("_", " ").title()
        title = f"{model} · {_tree_units(tree)}" if annotate else f"{model} · node decisions"
        ax = _axes(ax, title=title, xlabel=f"Tree step (expiry at {tree.total_steps})", ylabel=ylabel)
        edges = tree.edges_table().to_records()
        segments = [
            (locations[edge["step"], edge["parent"]], locations[edge["step"] + 1, edge["child"]]) for edge in edges
        ]
        if segments:
            ax.add_collection(LineCollection(segments, colors=_MUTED, linewidths=1.0 if annotate else 0.55, alpha=0.65))
            if probabilities is None and annotate and len(widths) <= 4:
                branches = Counter((edge["step"], edge["parent"]) for edge in edges)
                probabilities = max(branches.values()) <= 2 and len({(x, y + v) for (x, y), (_, v) in segments}) == len(
                    edges
                )
            if probabilities:
                centers = [(x + 0.5, (y + v) / 2) for (x, y), (_, v) in segments]
                for center, edge in zip(centers, edges, strict=True):
                    ax.text(
                        *center,
                        f"{edge['probability']:.1%}",
                        ha="center",
                        va="center",
                        fontsize=8,
                        color=_INK,
                        bbox={"facecolor": ax.get_facecolor(), "edgecolor": "none", "pad": 1},
                    )
        if annotate:
            ax.update_datalim(list(locations.values()))
            ax.margins(x=0.12, y=0.12)
            for row in nodes:
                face = _decision_color(row["decision"])
                ax.text(
                    row["step"],
                    row[state],
                    _tree_label(row, state),
                    fontsize=7.5 if max(widths.values()) == 5 else 8,
                    ha="center",
                    va="center",
                    linespacing=1.0,
                    color=_INK if face == _MUTED else "white",
                    bbox={"boxstyle": "round,pad=0.3", "edgecolor": "none", "facecolor": face},
                )
        else:
            # A dotted guide marks each step where the pricer takes an action, such as an issuer call, when
            # actions are occasional events; an American tree that exercises at most steps needs none.
            acting = sorted({x for decision, points in grouped.items() if _action(decision) for x, _ in points})
            occasional = 2 * len(acting) <= len(widths)
            if occasional:
                for step in acting:
                    ax.axvline(step, color=_MUTED, linestyle=":", linewidth=0.9, zorder=0)
            size = 20 if len(nodes) < 300 else 7
            action = 40 if occasional else 2 * size
            for decision, points in grouped.items():
                x, y = zip(*points, strict=True)
                ax.scatter(
                    x,
                    y,
                    label=decision.replace("_", " ").capitalize() if decision else "Node",
                    color=_decision_color(decision),
                    marker={None: "o", "hold": "o", "maturity": "s", "call": "v", "put": "^"}.get(decision, "D"),
                    s=action if _action(decision) else size,
                    linewidths=0,
                    zorder=3,
                )
            _legend(ax)
        if len(widths) <= 10:
            ax.set_xticks(sorted(widths))
        else:
            _integer_ticks(ax)
        if state == "short_rate":
            _percent(ax)
        return ax

    def exercise_values(self, *, step: int, ax: Axes | None = None) -> Axes:
        """Compare the value of continuing with available exercise alternatives at one tree level.

        Missing alternatives produce gaps. A distinct cum-dividend exercise value is
        plotted against ex-dividend spot.

        Parameters
        ----------
        step : int
            Original zero-based level in the captured window. Select a decision
            level before maturity where the engine reports both alternatives.
        ax : Axes or None
            Destination axes. Omit to create a figure.

        Returns:
        -------
        Axes
            Native amounts by underlying quote, decimal short rate or node index.
            Markers identify the value rolled back at nodes where the pricer
            chose an action. This value may include cashflows or smoothing.

        Raises:
        ------
        ValueError
            If the level is missing, lacks continuation or exercise alternatives,
            or its native data cannot be exported.
        ImportError
            If Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.models.capture import TreeDataset
        >>> node = dict(
        ...     step=0, index=0, time=0.0, spot=95.0, value=7.5, continuation=7.5, exercise_value=5.0, decision="hold"
        ... )
        >>> tree = TreeDataset.from_json(
        ...     json.dumps(
        ...         dict(
        ...             model="binomial",
        ...             total_steps=3,
        ...             start_step=0,
        ...             end_step=0,
        ...             truncated=True,
        ...             root_value=7.5,
        ...             nodes=[node],
        ...             edges=[],
        ...         )
        ...     )
        ... )
        >>> len(tree.plot.exercise_values(step=0, ax=Figure().subplots()).lines)
        2
        """
        tree = self._obj
        rows = [row for row in tree.nodes_table().to_records() if row["step"] == step]
        if not rows:
            raise ValueError(f"Choose a captured step from {tree.start_step} to {tree.end_step}.")
        fields = {"call_value": "Call", "put_value": "Put", "conversion_value": "Conversion"}
        if not any(row[field] is not None for row in rows for field in fields):
            fields = {"exercise_value": "Immediate exercise", "cum_exercise_value": "Cum-dividend exercise"}
        series = {
            field: label
            for field, label in {"continuation": "Continuation", **fields}.items()
            if any(row[field] is not None for row in rows)
        }
        if "continuation" not in series or len(series) < 2:
            raise ValueError("Choose a decision step with both continuation and exercise alternatives.")
        state, xlabel = _tree_state(rows)
        rows.sort(key=lambda row: row[state])
        ax = _axes(
            ax,
            title=f"Exercise decision · step {step} ({rows[0]['time']:.3g}y)",
            xlabel=xlabel,
            ylabel=f"Value ({_tree_units(tree)})",
        )
        for field, label in series.items():
            values = [row[field] if row[field] is not None else nan for row in rows]
            ax.plot([row[state] for row in rows], values, marker="o", markersize=3.5, label=label)
        for decision in sorted({row["decision"] for row in rows if row["decision"] not in {None, "hold", "maturity"}}):
            points = [
                (row[state], row["value"]) for row in rows if row["decision"] == decision and row["value"] is not None
            ]
            if points:
                x, y = zip(*points, strict=True)
                ax.scatter(
                    x,
                    y,
                    facecolors="none",
                    edgecolors=_decision_color(decision),
                    linewidths=1.5,
                    s=60,
                    label=f"Node value · {decision.replace('_', ' ')}",
                    zorder=3,
                )
        if state == "short_rate":
            from matplotlib.ticker import PercentFormatter

            ax.xaxis.set_major_formatter(PercentFormatter(xmax=1))
        _legend(ax)
        return ax


class FxDeltaVolSurfacePlots(_ObjectPlots):
    """Charts of a ``FxDeltaVolSurface``, reached as ``surface.plot``.

    ``surface.plot()`` compares smiles at the market delta pillars.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import FxDeltaVolSurface
    >>> quotes = FxDeltaVolSurface("FX", "EUR/USD", [1.0], [0.09], [-0.01], [0.002])
    >>> ax = quotes.plot(ax=Figure().subplots())
    >>> len(ax.lines[0].get_ydata())
    3
    """

    __slots__ = ()
    _obj: FxDeltaVolSurface

    def __call__(self, *, expiries: Sequence[float] | None = None, ax: Axes | None = None) -> Axes:
        """Compare FX volatility smiles at market delta pillars across quoted expiries.

        Quotes are premium-unadjusted forward deltas. The engine recovers put and
        call vols from risk reversals and arithmetic butterflies at 25 delta and,
        when available, 10 delta. ATM is the delta-neutral straddle.

        Parameters
        ----------
        expiries : sequence of float or None
            Distinct quoted expiries in years, in legend order. Defaults to all.
            Only exact stored expiries are accepted.
        ax : Axes or None
            Existing axes or None for a new figure.

        Returns:
        -------
        Axes
            Annualized decimal implied volatilities formatted as percentages.
            Put, ATM and call pillars are equally spaced categorical coordinates.

        Raises:
        ------
        ValueError
            If expiries is empty, repeated or contains an unquoted maturity,
            or the native engine cannot recover the pillar volatilities.
        ImportError
            If Matplotlib is unavailable.
        """
        surface = self._obj
        from matplotlib.ticker import FixedLocator

        from finstack_quant.models.volatility import get_fx_delta_pillar_vols

        quoted = surface.expiries
        selected = quoted if expiries is None else list(expiries)
        if not selected or len(set(selected)) != len(selected) or not set(selected).issubset(quoted):
            raise ValueError("Select one or more distinct quoted expiries in years.")
        ax = _axes(
            ax, title=f"{surface.pair} · delta smile", xlabel="Forward delta pillar", ylabel="Implied volatility"
        )
        order = ["put_25d", "atm", "call_25d"]
        if surface.rr_10d is not None:
            order = ["put_10d", *order, "call_10d"]
        ticks = {-2: "10Δ put", -1: "25Δ put", 0: "ATM", 1: "25Δ call", 2: "10Δ call"}
        for expiry in selected:
            vols = get_fx_delta_pillar_vols(surface, quoted.index(expiry))
            x = range(-2, 3) if len(order) == 5 else range(-1, 2)
            ax.plot(x, [vols[i] for i in order], marker="o", label=f"{surface.id} · {expiry:g}y")
        ax.xaxis.set_major_locator(FixedLocator(list(ticks)))
        ax.xaxis.set_major_formatter(lambda value, _pos: ticks.get(value, ""))
        _percent(ax)
        _legend(ax)
        return ax
