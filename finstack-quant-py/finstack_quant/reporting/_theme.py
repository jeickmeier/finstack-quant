"""House colours for notebook charts and DataFrames.

Examples:
--------
>>> from finstack_quant.reporting._theme import _colormap
>>> _colormap(signed=True).name
'finstack_signed'
"""

from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from matplotlib.colors import LinearSegmentedColormap


_INK = "#051C32"
_LABEL = "#455B70"
_MUTED = "#788FA9"
_GRID = "#DBE5F0"
_COBALT = "#145BEC"
_SECONDARY = "#007C9C"
# Keep gold out of the ordinary series cycle and signed exposures.
_ADVERSE = "#B7822B"
_ADVERSE_TEXT = "#88580D"
_LEVELS = ("#EDF6FF", "#A6DAFF", "#529CF4", _COBALT, "#00295D")
_DIVERGING = ("#86551E", "#E3BA75", "#FAFAF9", "#80C8FF", "#00295D")


def _colormap(*, signed: bool) -> LinearSegmentedColormap:
    """Use an odd number of shades to keep zero neutral on a symmetric scale."""
    from matplotlib.colors import LinearSegmentedColormap

    name, palette = ("finstack_signed", _DIVERGING) if signed else ("finstack_levels", _LEVELS)
    return LinearSegmentedColormap.from_list(name, palette, N=257)
