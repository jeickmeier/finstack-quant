"""Diagnose counterparty exposure and the cost of credit and funding adjustments.

Examples:
--------
>>> import json
>>> from matplotlib.figure import Figure
>>> from finstack_quant import margin
>>> data = json.loads(margin.schema.get("exposure_profile.schema.json"))["examples"][0]
>>> profile = margin.ExposureProfile.from_json(json.dumps(data))
>>> _ = profile.plot(ax=Figure().subplots())
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal

from ._accessor import _ObjectPlots
from ._style import _INK, _MUTED, _SECONDARY, _axes, _legend, _money_axis, _scale, _sign_colors, _waterfall

if TYPE_CHECKING:
    from matplotlib.axes import Axes

    from finstack_quant.margin import ExposureProfile, ImProfile, XvaResult


_DENSE_GRID = 40


def _marker(markers: bool | None, count: int, shape: str) -> str | None:
    """Mark each date on sparse grids only, unless the caller chooses."""
    show = count <= _DENSE_GRID if markers is None else markers
    return shape if show else None


class ExposureProfilePlots(_ObjectPlots):
    """Charts of an ``ExposureProfile``, reached as ``profile.plot``.

    ``profile.plot()`` compares positive and negative exposure with the expected mark.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import margin
    >>> data = json.loads(margin.schema.get("exposure_profile.schema.json"))["examples"][0]
    >>> profile = margin.ExposureProfile.from_json(json.dumps(data))
    >>> ax = profile.plot(ax=Figure().subplots())
    >>> ax.get_ylabel()
    'USD'
    """

    __slots__ = ()
    _obj: ExposureProfile

    def __call__(self, *, markers: bool | None = None, legend_loc: str = "outside", ax: Axes | None = None) -> Axes:
        """Compare positive and negative exposure magnitudes with signed expected marks.

        Exposure is on the profile's own model clock. EPE and ENE are nonnegative
        expectations in its reporting currency.

        Parameters
        ----------
        markers : bool or None
            Mark each exposure date. None (default) marks grids of up to 40
            dates and draws plain lines on denser grids, such as daily margin
            call dates.
        legend_loc : str
            "outside" (default) places the legend to the right of the plotting
            area, clear of the data. Any Matplotlib legend location, such as
            "upper right", places it inside.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Positive and negative exposure and signed mark-to-market by year fraction.

        Raises:
        ------
        ValueError
            Profile validation fails, including an incomplete simulation.
        ImportError
            Matplotlib is unavailable.
        """
        profile = self._obj
        profile.validate()
        basis = profile.basis["kind"].replace("_", " ")
        times = profile.times
        factor, suffix = _scale([*profile.epe, *profile.ene, *profile.mtm_values])
        ax = _axes(
            ax, title=f"Expected exposure · {basis}", xlabel="Model time (years)", ylabel=f"{profile.currency}{suffix}"
        )
        _money_axis(ax, factor)
        count = len(times)
        ax.plot(times, profile.epe, marker=_marker(markers, count, "o"), label="EPE")
        ax.plot(times, profile.ene, marker=_marker(markers, count, "s"), label="ENE magnitude")
        ax.plot(
            times, profile.mtm_values, ls="--", marker=_marker(markers, count, "."), color=_MUTED, label="Expected MTM"
        )
        _legend(ax, legend_loc)
        return ax


class ImProfilePlots(_ObjectPlots):
    """Charts of an ``ImProfile``, reached as ``profile.plot``.

    ``profile.plot()`` shows the expected posted initial margin over time.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.margin import ImProfile, NettingSetId
    >>> profile = ImProfile(
    ...     as_of="2025-01-01",
    ...     currency="USD",
    ...     netting_set=NettingSetId.bilateral("bank", "csa"),
    ...     source_id="projection",
    ...     dates=["2025-01-01", "2026-01-01"],
    ...     im_values=[100, 0],
    ... )
    >>> ax = profile.plot(ax=Figure().subplots())
    >>> ax.lines[0].get_ydata().tolist()
    [100.0, 0.0]
    """

    __slots__ = ()
    _obj: ImProfile

    def __call__(self, *, ax: Axes | None = None) -> Axes:
        """Show the expected posted initial margin over the funding horizon.

        Amounts are in the profile's currency and include the initial observation. A
        funding calculation keeps its profile in ``MvaResult.im_profile``.

        Parameters
        ----------
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Posted initial margin on the profile's year fractions.

        Raises:
        ------
        ValueError
            The dated initial margin profile fails validation.
        ImportError
            Matplotlib is unavailable.
        """
        profile = self._obj
        profile.validate()
        times, values = profile.times, profile.im_values
        factor, suffix = _scale(values)
        ax = _axes(
            ax, title="Expected posted initial margin", xlabel="Time (years)", ylabel=f"{profile.currency}{suffix}"
        )
        _money_axis(ax, factor)
        ax.plot(times, values, color=_SECONDARY, marker="o")
        ax.fill_between(times, values, color=_SECONDARY, alpha=0.13)
        return ax


class XvaResultPlots(_ObjectPlots):
    """Charts of an ``XvaResult``, reached as ``result.plot``.

    ``result.plot(unit=...)`` bridges the adjustments to the total cost,
    ``result.plot.buckets(unit=...)`` splits one of them by time bucket, and
    ``result.plot.effective_exposure(unit=...)`` compares expected positive exposure
    with its running maximum. ``unit`` names the reporting currency, which the
    result does not carry.

    Examples:
    --------
    >>> import json
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant import margin
    >>> data = json.loads(margin.schema.get("xva_result.schema.json"))["examples"][0]
    >>> result = margin.XvaResult.from_json(json.dumps(data))
    >>> ax = result.plot(unit="USD", ax=Figure().subplots())
    >>> bool(ax.patches[-1].get_height() == result.total_xva)
    True
    """

    __slots__ = ()
    _obj: XvaResult

    def __call__(self, *, unit: str, ax: Axes | None = None) -> Axes:
        """Trace the credit and funding adjustments to the total cost in a waterfall.

        The desk's cost convention shows the DVA benefit with reversed sign, preserves
        signed FVA and omits uncomputed legs.

        Parameters
        ----------
        unit : str
            Original reporting currency label, with no conversion or scaling.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Component costs and benefits ending with the engine's total XVA.

        Raises:
        ------
        ImportError
            Matplotlib is unavailable.
        """
        result = self._obj
        legs = {"CVA": result.cva}
        if result.dva is not None:
            legs["-DVA"] = -result.dva
        if result.fva is not None:
            legs["FVA"] = result.fva
        if result.mva is not None:
            legs["MVA"] = result.mva
        ax = _axes(ax, title="Valuation adjustments", xlabel="", ylabel=f"Cost ({unit})")
        _money_axis(ax, 1.0)
        return _waterfall(ax, list(legs), list(legs.values()), ("Total XVA", result.total_xva))

    def buckets(self, *, unit: str, leg: Literal["cva", "dva", "fva", "mva"] = "cva", ax: Axes | None = None) -> Axes:
        """Identify which time buckets contribute most to a single adjustment.

        DVA retains its native positive benefit convention here. Other legs use positive
        cost.

        Parameters
        ----------
        unit : str
            Reporting currency label, which must match the IM profile for MVA.
        leg : str, default "cva"
            Choose "cva", "dva" or "fva" for model-year endpoints including
            time zero, or "mva" for dated funding interval ends.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Signed contributions per bucket in their original units and order.

        Raises:
        ------
        ValueError
            The leg is unknown, bucket detail is unavailable or MVA currency differs.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import margin
        >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve
        >>> data = json.loads(margin.schema.get("exposure_profile.schema.json"))["examples"][0]
        >>> profile = margin.ExposureProfile.from_json(json.dumps(data))
        >>> df = DiscountCurve.flat("USD", profile.as_of, 0.04, "act_365f")
        >>> hz = HazardCurve.flat("Bank", profile.as_of, 0.02, 0.4, "act_365f")
        >>> result = margin.compute_cva(profile, hz, df, 0.4)
        >>> ax = result.plot.buckets(unit="USD", ax=Figure().subplots())
        >>> len(ax.patches) == len(result.cva_rows)
        True
        """
        result = self._obj
        if leg == "mva":
            detail = result.mva_detail
            if detail is None or not detail.intervals:
                raise ValueError("MVA interval detail is unavailable")
            if unit != detail.im_profile.currency:
                raise ValueError("MVA currency must match the posted IM profile")
            labels = [interval["end"]["date"] for interval in detail.intervals]
            values = [interval["contribution"] for interval in detail.intervals]
            xlabel = "Interval end"
        else:
            if leg not in ("cva", "dva", "fva"):
                raise ValueError("Select cva, dva, fva or mva")
            rows = result.cva_rows if leg == "cva" else result.dva_rows if leg == "dva" else result.fva_rows
            if not rows:
                raise ValueError(f"{leg.upper()} bucket detail is unavailable")
            labels = [f"{row['time']:.5g}" for row in rows]
            values = [row["contribution"] for row in rows]
            xlabel = "Bucket end (model years)"
        direction = "Benefit" if leg == "dva" else "Cost"
        ax = _axes(ax, title=f"{leg.upper()} contributions", xlabel=xlabel, ylabel=f"{direction} ({unit})")
        _money_axis(ax, 1.0)
        ax.bar(range(len(values)), values, color=_sign_colors(values))
        step = max(1, (len(labels) + 8) // 9)
        ax.set_xticks(range(0, len(labels), step), labels[::step], rotation=35, ha="right")
        ax.axhline(0, color=_MUTED, linewidth=0.8)
        return ax

    def effective_exposure(
        self, *, unit: str, markers: bool | None = None, legend_loc: str = "outside", ax: Axes | None = None
    ) -> Axes:
        """Compare expected positive exposure with the engine's effective exposure.

        Effective EPE is the engine's time-weighted figure over at most the first year.

        Parameters
        ----------
        unit : str
            Reporting currency label from the exposure run. No values are rescaled.
        markers : bool or None
            Mark each EPE date. None (default) marks grids of up to 40 dates and
            draws a plain line on denser grids.
        legend_loc : str
            "outside" (default) places the legend to the right of the plotting
            area, clear of the data. Any Matplotlib legend location, such as
            "upper right", places it inside.
        ax : Axes or None
            Existing panel to draw on. Omit to create a new figure.

        Returns:
        -------
        Axes
            Exposure paths in model years with a horizontal effective EPE
            reference. The running maximum is drawn as a wide translucent band
            under a thin dashed effective EPE line, so both stay visible where
            they nearly coincide.

        Raises:
        ------
        ValueError
            Either exposure path is absent.
        ImportError
            Matplotlib is unavailable.

        Examples:
        --------
        >>> import json
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant import margin
        >>> data = json.loads(margin.schema.get("xva_result.schema.json"))["examples"][0]
        >>> result = margin.XvaResult.from_json(json.dumps(data))
        >>> ax = result.plot.effective_exposure(unit="USD", ax=Figure().subplots())
        >>> len(ax.lines)
        3
        """
        result = self._obj
        epe, effective = result.epe_profile, result.effective_epe_profile
        if not epe or not effective:
            raise ValueError("Both positive and effective exposure profiles are required")
        ax = _axes(ax, title="Effective exposure", xlabel="Model time (years)", ylabel=unit)
        _money_axis(ax, 1.0)
        ax.plot([t for t, _ in epe], [v for _, v in epe], label="EPE", marker=_marker(markers, len(epe), "o"))
        ax.step(
            [t for t, _ in effective],
            [v for _, v in effective],
            where="pre",
            linewidth=4,
            alpha=0.55,
            zorder=2,
            label="Running maximum",
        )
        ax.axhline(result.effective_epe, linestyle="--", linewidth=1.1, color=_INK, zorder=4, label="Effective EPE")
        _legend(ax, legend_loc)
        return ax
