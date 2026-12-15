"""The quarterly P&L statement model the borrower fixtures build on."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Final

from finstack_quant.statements import ModelBuilder

DEMO_PL_PERIODS: Final = (
    "2024Q1",
    "2024Q2",
    "2024Q3",
    "2024Q4",
    "2025Q1",
    "2025Q2",
    "2025Q3",
    "2025Q4",
)
DEMO_PL_REVENUE: Final = (100.0, 104.0, 108.0, 112.0, 116.0, 120.0, 124.0, 128.0)
DEMO_PL_COGS: Final = (55.0, 57.0, 59.0, 61.0, 63.0, 65.0, 67.0, 69.0)
DEMO_PL_OPEX: Final = (18.0, 18.0, 19.0, 19.0, 20.0, 20.0, 21.0, 21.0)


def demo_pl_builder(
    model_id: str = "demo-pl",
    *,
    periods: Sequence[str] | None = None,
    revenue: Sequence[float] | None = None,
    cogs: Sequence[float] | None = None,
    opex: Sequence[float] | None = None,
    actual_through: str | None = None,
    currency: str = "USD",
    margins: bool = True,
    values: Mapping[str, Sequence[float]] | None = None,
    computes: Mapping[str, str] | None = None,
) -> ModelBuilder:
    """Build the shared quarterly P&L ``ModelBuilder`` without calling ``build``.

    Lines are always ``revenue``, ``cogs``, ``gross_profit`` (computed),
    ``opex``, and ``ebitda`` (computed). Currency metadata is stamped so
    downstream DCF and credit analysis use consistent units. All derived lines are computed
    in-model via ``compute``; nothing is precomputed in Python.

    The caller extends the builder before it calls ``build``, as
    ``_shared.borrower_model`` does.

    Args:
        model_id: Model identifier.
        periods: Period identifiers. Defaults to eight quarters, 2024Q1 through
            2025Q4.
        revenue: One value per period. A list shorter than *periods* populates
            only the leading periods, leaving the tail for a forecast to supply.
        cogs: Cost of goods sold, same length rules as *revenue*.
        opex: Operating expense, same length rules as *revenue*.
        actual_through: Last actual period. Defaults to the last period of the
            first half.
        currency: ISO 4217 code stamped as model ``currency`` metadata.
        margins: When true, also compute ``gross_margin`` and ``ebitda_margin``
            in percent.
        values: Extra value lines, ``{line_id: values}``, added after ``ebitda``.
        computes: Extra computed lines, ``{line_id: formula}``, added last.

    Returns:
        A configured, unbuilt builder.

    Raises:
        ValueError: If *periods* is empty or a value list is longer than it.
    """
    ids = list(periods) if periods is not None else list(DEMO_PL_PERIODS)
    if not ids:
        msg = "periods must not be empty"
        raise ValueError(msg)

    def _pairs(line_id: str, vals: Sequence[float]) -> list[tuple[str, float]]:
        if len(vals) > len(ids):
            msg = f"{line_id} has {len(vals)} values but only {len(ids)} periods"
            raise ValueError(msg)
        return [(period, float(v)) for period, v in zip(ids, vals, strict=False)]

    builder = ModelBuilder(model_id)
    builder.periods(
        f"{ids[0]}..{ids[-1]}",
        actual_through if actual_through is not None else ids[(len(ids) + 1) // 2 - 1],
    )
    builder.with_meta("currency", currency)

    builder.value("revenue", _pairs("revenue", revenue if revenue is not None else DEMO_PL_REVENUE))
    builder.value("cogs", _pairs("cogs", cogs if cogs is not None else DEMO_PL_COGS))
    builder.compute("gross_profit", "revenue - cogs")
    builder.value("opex", _pairs("opex", opex if opex is not None else DEMO_PL_OPEX))
    builder.compute("ebitda", "gross_profit - opex")

    for line_id, vals in (values or {}).items():
        builder.value(line_id, _pairs(line_id, vals))
    if margins:
        builder.compute("gross_margin", "gross_profit / revenue")
        builder.compute("ebitda_margin", "ebitda / revenue")
    for line_id, formula in (computes or {}).items():
        builder.compute(line_id, formula)
    return builder
