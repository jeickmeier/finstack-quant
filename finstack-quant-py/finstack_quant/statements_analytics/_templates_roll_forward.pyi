"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/templates_roll_forward.rs``."""

from __future__ import annotations

from finstack_quant.statements import ModelBuilder

# Roll-forward template

def add_roll_forward(
    builder: ModelBuilder,
    name: str,
    increases: list[str],
    decreases: list[str],
    opening: float = 0.0,
) -> None:
    """
    Apply the roll-forward template (Beginning + Increases - Decreases = Ending) to a model builder.

    Adds ``{name}_beg`` and ``{name}_end`` nodes to the builder. Each
    subsequent period starts at the preceding period’s ending balance.

    Parameters
    ----------
    builder : ModelBuilder
        Active builder to which the beginning and ending balance nodes are added.
    name : str
        Prefix used to name the generated beginning and ending balance nodes.
    increases : list[str]
        Existing node IDs whose period values increase the ending balance.
    decreases : list[str]
        Existing node IDs whose period values decrease the ending balance.
    opening : float, optional
        Beginning balance of the first period in the same units as the flows.
        Defaults to zero.

    Raises
    ------
    ValueError
        If the builder has already been consumed. Model building validates
        the opening balance, generated identifiers, and formula references.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import add_roll_forward
    >>> from finstack_quant.statements import ModelBuilder
    >>> builder = ModelBuilder("template")
    >>> _ = builder.periods("2025Q1..Q2")
    >>> _ = builder.value("adds", [("2025Q1", 10.0), ("2025Q2", 12.0)])
    >>> add_roll_forward(builder, "balance", ["adds"], [], opening=100.0)
    >>> builder.build().has_node("balance_end")
    True

    """
    ...
