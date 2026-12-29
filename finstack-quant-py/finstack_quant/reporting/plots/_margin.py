"""Inspect collateral cash flows, initial margin and regulatory exposure results.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.margin import CsaSpec, VmCalculator
>>> from finstack_quant.reporting import plots
>>> calls = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).generate_margin_calls([("2025-01-02", 1e6)], 0.0)
>>> _ = plots.vm_calls(calls, ax=Figure().subplots())
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ._accessor import _ObjectPlots
from ._style import (
    _COBALT,
    _INK,
    _MUTED,
    _SECONDARY,
    _axes,
    _font,
    _legend,
    _money_axis,
    _scale,
    _sign_colors,
    _tenor_years,
)

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.core.table import ArrowTable
    from finstack_quant.margin import EadResult, FrtbSbaResult, FrtbSensitivities, ImResult
    from finstack_quant.portfolio import PortfolioMarginResult


def vm_calls(calls: ArrowTable, *, ax: Axes | None = None) -> Axes:
    """Show variation margin transfers by settlement date from the desk's perspective.

    Parameters
    ----------
    calls : ArrowTable
        Output of ``VmCalculator.generate_margin_calls`` in one currency.
        Positive bars are postings, negative bars collections. Each transfer
        retains its own bar even when several settle on the same day.
    ax : Axes or None
        Existing panel to draw on. Omit to create a new figure.

    Returns:
    -------
    Axes
        Cash outflows in schedule order with no bars for dates without calls.

    Raises:
    ------
    KeyError
        A required call schedule column is absent.
    ValueError
        The schedule is empty or mixes currencies or unsupported call types.
    ImportError
        Matplotlib is unavailable.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.margin import CsaSpec, VmCalculator
    >>> from finstack_quant.reporting import plots
    >>> vm = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
    >>> calls = vm.generate_margin_calls([("2024-06-17", 1e6), ("2024-06-18", 4e5)], 0.0)
    >>> ax = plots.vm_calls(calls, ax=Figure().subplots())
    >>> [float(bar.get_height()) for bar in ax.patches]
    [-1000000.0, 600000.0]
    """
    data = calls.to_dict()
    currencies = set(data["currency"])
    if len(currencies) != 1:
        raise ValueError("Provide a nonempty VM schedule in one currency")
    signs = {"variation_margin_post": 1, "variation_margin_collect": -1}
    if not set(data["call_type"]).issubset(signs):
        raise ValueError("Expected only VM post and collect calls")
    amounts = [signs[kind] * amount for kind, amount in zip(data["call_type"], data["amount"], strict=True)]
    ax = _axes(
        ax,
        title="Variation margin · post (+) / collect (-)",
        xlabel="Settlement date",
        ylabel=f"Outflow ({currencies.pop()})",
    )
    ax.bar(range(len(amounts)), amounts, color=[_MUTED if v > 0 else _COBALT for v in amounts])
    step = max(1, (len(amounts) + 7) // 8)
    ax.set_xticks(
        range(0, len(amounts), step),
        [str(d) for d in data["settlement_date"][::step]],
        rotation=30,
        ha="right",
    )
    ax.axhline(0, color=_MUTED, linewidth=0.8)
    return ax


class ImResultPlots(_ObjectPlots):
    """Charts of an ``ImResult``, reached as ``result.plot``.

    ``result.plot()`` ranks the initial margin components.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.margin import ScheduleImCalculator
    >>> calc = ScheduleImCalculator.from_registry_id("bcbs_iosco")
    >>> result = calc.calculate_for_notional(1e6, "USD", "interest_rate", 5.0, "2025-01-15")
    >>> ax = result.plot(ax=Figure().subplots())
    >>> float(ax.patches[0].get_width())
    40000.0
    """

    __slots__ = ()
    _obj: ImResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Rank the initial margin components published by the selected methodology.

        The result comes from SIMM, a schedule or haircuts. Component margins need not
        sum to the total after diversification. Approximate results are labelled.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Horizontal component bars in the initial margin currency.

        Raises:
        ------
        ValueError
            Component amounts are missing or in inconsistent currencies.
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        total = result.amount
        components = {}
        for key in result.breakdown_keys():
            amount = result.breakdown_amount(key)
            if amount is None or amount.currency != total.currency:
                raise ValueError(f"Missing or mismatched margin amount for {key}")
            components[key] = amount.amount
        method = str(result.methodology).upper()
        status = " · approximate" if result.approximation else ""
        title = f"{method} components · IM {total.amount:,.2f}{status}"
        return _ranked(components, title, str(total.currency), ax)


def _ranked(values: dict[str, float], title: str, unit: str, ax: Axes | None) -> Axes:
    if not values:
        raise ValueError("No components were reported")
    labels = sorted(values, key=lambda key: values[key])
    ax = _axes(ax, title=title, xlabel=unit, ylabel="", grid="x")
    ax.barh([key.replace("_", " ") for key in labels], [values[key] for key in labels], color=_SECONDARY)
    return ax


class PortfolioMarginResultPlots(_ObjectPlots):
    """Charts of a ``PortfolioMarginResult``, reached as ``result.plot``.

    ``result.plot()`` compares initial and variation margin by netting set.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import portfolio
    >>> data = json.loads(portfolio.schema.get("portfolio_margin_result.schema.json"))["examples"][0]
    >>> result = portfolio.PortfolioMarginResult.from_json(json.dumps(data))
    >>> ax = result.plot(ax=Figure().subplots())
    >>> len(ax.containers)
    2
    """

    __slots__ = ()
    _obj: PortfolioMarginResult

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Compare initial margin and signed variation margin across netting sets.

        Amounts are in the run's base currency. Positive variation margin is posted and
        negative variation margin collected. Partial and approximate calculations are
        flagged on the affected labels.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Paired amounts per netting set. VM collections remain separate from IM.

        Raises:
        ------
        ValueError
            No netting sets are available or an amount differs from the base currency.
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        sets = result.by_netting_set
        if not sets:
            raise ValueError("Portfolio has no netting sets")
        labels = []
        for key, row in sets.items():
            if any(str(m.currency) != result.base_currency for m in (row.initial_margin, row.variation_margin)):
                raise ValueError(f"Netting set {key} is not in {result.base_currency}")
            flags = (" · partial" if row.is_partial else "") + (" · approximate" if row.is_approximate else "")
            labels.append(f"{key}{flags}")
        ax = _axes(
            ax, title=f"Margin by netting set · {result.as_of}", xlabel=result.base_currency, ylabel="", grid="x"
        )
        ax.barh(
            [i + 0.2 for i in range(len(sets))],
            [s.initial_margin.amount for s in sets.values()],
            height=0.38,
            label="IM",
        )
        ax.barh(
            [i - 0.2 for i in range(len(sets))],
            [s.variation_margin.amount for s in sets.values()],
            height=0.38,
            label="VM",
        )
        ax.set_yticks(range(len(sets)), labels)
        ax.axvline(0, color=_MUTED, linewidth=0.8)
        _legend(ax)
        return ax


class FrtbSbaResultPlots(_ObjectPlots):
    """Charts of an ``FrtbSbaResult``, reached as ``result.plot``.

    ``result.plot(unit=...)`` compares the charges by risk class, and
    ``result.plot.scenarios(unit=...)`` the correlation scenarios with the all-in
    charge. ``unit`` names the base currency, which the result does not carry.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.margin import FrtbSbaEngine, FrtbSensitivities
    >>> book = FrtbSensitivities("USD")
    >>> book.add_girr_delta("USD", "USD-OIS", "5Y", 100_000.0)
    >>> ax = FrtbSbaEngine().calculate(book).plot(unit="USD", ax=Figure().subplots())
    >>> ax.get_yticklabels()[0].get_text()
    'GIRR'
    """

    __slots__ = ()
    _obj: FrtbSbaResult

    def __call__(self, *, unit: str, ax: Axes | None = None) -> Axes:
        """Compare FRTB sensitivity charges, default risk and residual risk.

        Delta, vega and curvature are the binding amounts. Default risk (DRC) and
        residual risk (RRAO) have their own rows, and the reported total includes both.

        Parameters
        ----------
        unit : str
            Original base currency of the sensitivity book, used as a label only.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Grouped charges by risk class plus DRC and RRAO, even for a portfolio
            with no sensitivity measures.

        Raises:
        ------
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        measures = {
            "Delta": result.delta_by_risk_class,
            "Vega": result.vega_by_risk_class,
            "Curvature": result.curvature_by_risk_class,
        }
        series = [(key, data) for key, data in measures.items() if data]
        classes = sorted({name for _, data in series for name in data})
        title = f"FRTB charges · {result.binding_scenario} correlation"
        ax = _axes(ax, title=title, xlabel=f"{unit} · Total {result.total:z,.2f}", ylabel="", grid="x")
        width = 0.8 / max(1, len(series))
        for i, (label, data) in enumerate(series):
            offset = (i - (len(series) - 1) / 2) * width
            ax.barh([classes.index(k) + offset for k in data], list(data.values()), height=width, label=label)
        n = len(classes)
        extras = ax.barh([n, n + 1], [result.drc, result.rrao], height=0.64, color=_INK)
        ax.bar_label(extras, fmt="{:z,.2f}", padding=3, color=_INK, fontfamily=_font(mono=True))
        ax.margins(x=0.25)
        labels = [name.replace("_", " ").upper() for name in classes]
        ax.set_yticks(range(n + 2), [*labels, "DRC", "RRAO"])
        _legend(ax)
        return ax

    def scenarios(self, *, unit: str, ax: Axes | None = None) -> Axes:
        """Compare FRTB correlation scenarios with the all-in charge.

        Scenario bars include delta, vega and curvature. The separate total includes the
        default risk charge (DRC) and residual risk add-on (RRAO) shown below the chart.

        Parameters
        ----------
        unit : str
            Original base currency of the sensitivity book, used as a label only.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Evaluated sensitivity charges in low, medium, high order with the
            binding scenario marked and the reported total alongside.

        Raises:
        ------
        ValueError
            The engine's binding scenario is absent from the evaluated charges.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.margin import FrtbSbaEngine, FrtbSensitivities
        >>> book = FrtbSensitivities("USD")
        >>> book.add_girr_delta("USD", "USD-OIS", "5Y", 100_000.0)
        >>> ax = FrtbSbaEngine().calculate(book).plot.scenarios(unit="USD", ax=Figure().subplots())
        >>> len(ax.patches)
        4
        """
        result = self._obj
        charges = result.scenario_charges
        names = [key for key in ("low", "medium", "high") if key in charges]
        binding = result.binding_scenario
        if binding not in names:
            raise ValueError("Missing binding FRTB scenario")
        summary = f"DRC {result.drc:z,.2f} · RRAO {result.rrao:z,.2f}"
        ax = _axes(ax, title="FRTB scenarios and total charge", xlabel=summary, ylabel=unit)
        labels = [name.title() + (" (binding)" if name == binding else "") for name in names]
        colors = [_SECONDARY if name == binding else _MUTED for name in names]
        values = [charges[name] for name in names]
        bars = ax.bar([*labels, "Total"], [*values, result.total], color=[*colors, _INK])
        ax.axvline(len(names) - 0.5, color=_MUTED, linestyle=":", linewidth=0.8)
        ax.bar_label(bars, fmt="{:z,.2f}", padding=3, color=_INK, fontfamily=_font(mono=True))
        ax.margins(y=0.14)
        return ax


class EadResultPlots(_ObjectPlots):
    """Charts of an ``EadResult``, reached as ``result.plot``.

    ``result.plot(unit=...)`` ranks the SA-CCR add-ons by asset class. ``unit`` names
    the netting set currency, which the result does not carry.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import margin
    >>> data = json.loads(margin.schema.get("ead_result.schema.json"))["examples"][0]
    >>> result = margin.EadResult.from_json(json.dumps(data))
    >>> ax = result.plot(unit="USD", ax=Figure().subplots())
    >>> len(ax.patches)
    1
    """

    __slots__ = ()
    _obj: EadResult

    def __call__(self, *, unit: str, ax: Axes | None = None) -> Axes:
        """Rank SA-CCR asset-class add-ons before the exposure multiplier.

        The headline uses reported EAD, including any applicable margined-set cap.

        Parameters
        ----------
        unit : str
            Netting set reporting currency, used as a label without scaling.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Asset-class add-ons with EAD shown separately in the title.

        Raises:
        ------
        ValueError
            No asset-class add-ons were reported.
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        return _ranked(result.add_on_by_asset_class, f"SA-CCR add-ons · EAD {result.ead:,.2f}", unit, ax)


# Conventions stated by FrtbSensitivities for each delta and vega amount.
_FRTB_MOVES = {
    "girr": "per 1 pp rate move",
    "csr_non_sec": "per 1 pp spread move",
    "csr_sec_ctp": "per 1 pp spread move",
    "csr_sec_non_ctp": "per 1 pp spread move",
    "equity": "per 1% price move",
    "commodity": "per 1% price move",
    "fx": "per 1% FX move",
}


class FrtbSensitivitiesPlots(_ObjectPlots):
    """Charts of an ``FrtbSensitivities``, reached as ``sensitivities.plot``.

    ``sensitivities.plot(risk_class)`` shows one risk class's sensitivities by risk
    factor and vertex.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.margin import FrtbSensitivities
    >>> book = FrtbSensitivities("USD")
    >>> book.add_girr_delta("USD", "USD-OIS", "10Y", -50_000.0)
    >>> book.add_girr_delta("USD", "USD-OIS", "2Y", 20_000.0)
    >>> ax = book.plot("girr", ax=Figure().subplots())
    >>> [t.get_text() for t in ax.get_xticklabels()], ax.get_ylabel()
    (['2Y', '10Y'], 'Delta (USD)')
    """

    __slots__ = ()
    _obj: FrtbSensitivities

    def __call__(self, risk_class: str, *, kind: str = "delta", ax: Axes | None = None) -> Axes:
        """Draw one risk class's FRTB sensitivities by risk factor and vertex before any capital weighting.

        Amounts keep the container's conventions: GIRR and CSR deltas per one percentage
        point (100 bp) move, equity, commodity and FX deltas per relative 1% move, vega
        volatility-scaled.

        Parameters
        ----------
        risk_class : str
            Label from the container's export: "girr", "csr_non_sec",
            "csr_sec_ctp", "csr_sec_non_ctp", "equity", "commodity" or "fx".
        kind : str
            Exported sensitivity kind, "delta" (default), "vega", "repo_delta",
            "inflation_delta" or "xccy_basis_delta".
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Signed bars in base currency, one per risk factor and tenor, with
            tenors in maturity order within each curve, issuer or underlier.
            Amounts from one million read in millions or billions, as the axis
            label states.

        Raises:
        ------
        ValueError
            No sensitivity of that risk class and kind is present.
        ImportError
            Matplotlib is unavailable.
        """
        sensitivities = self._obj
        frame = sensitivities.to_pandas()
        rows = frame[(frame["risk_class"] == risk_class) & (frame["kind"] == kind)]
        if rows.empty:
            present = sorted({f"{r} {k}" for r, k in zip(frame["risk_class"], frame["kind"], strict=True)})
            raise ValueError(f"No {risk_class} {kind} sensitivities. Present: {present}")
        names = [c if isinstance(c, str) else str(i) for c, i in zip(rows["curve_id"], rows["issuer"], strict=True)]
        tenors = [t if isinstance(t, str) else None for t in rows["tenor"]]
        several = len(set(names)) > 1
        # Order tenors by maturity within each name; export order sorts them as text (10Y before 2Y).
        order = sorted(
            range(len(names)),
            key=lambda i: (names[i], _tenor_years((tenors[i] or "").split("/")[0]) or 0.0, tenors[i] or ""),
        )
        labels = [
            " · ".join(p for p in (names[i] if several or tenors[i] is None else None, tenors[i]) if p) for i in order
        ]
        values = [float(rows["amount"].iloc[i]) for i in order]
        currency = sensitivities.base_currency
        factor, suffix = _scale(values)
        move = f" {_FRTB_MOVES[risk_class]}" if kind == "delta" and risk_class in _FRTB_MOVES else ""
        title = f"FRTB {risk_class.replace('_', ' ').upper()} {kind.replace('_', ' ')} · {currency}{move}"
        ax = _axes(ax, title=title, xlabel="", ylabel=f"{kind.replace('_', ' ').capitalize()} ({currency}{suffix})")
        _money_axis(ax, factor)
        ax.bar(range(len(values)), values, color=_sign_colors(values))
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        rotate = len(labels) > 8 or any(len(label) > 8 for label in labels)
        ax.set_xticks(range(len(labels)), labels, rotation=35 if rotate else 0, ha="right" if rotate else "center")
        return ax
