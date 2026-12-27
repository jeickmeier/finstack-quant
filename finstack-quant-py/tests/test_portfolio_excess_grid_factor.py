"""Bindings for Task 8: credit excess returns, grid attribution, factor-Brinson.

Covers ``finstack_quant.portfolio.{cell_returns_from_reference,
cell_returns_from_curves, excess_returns, grid_attribution, grid_carino_link,
factor_brinson_attribution}`` and ``finstack_quant.analytics.constrained_least_squares``.

Every function gets: one golden re-pin against a value independently verified
in the Rust test suite, one keyword-argument call using the exact
``text_signature`` names, one JSON-text -> ``TypeError`` case (where the
function takes records), one domain error -> ``PortfolioError``/``AnalyticsError``
with the message content asserted, and one ``deny_unknown_fields`` rejection
(where the function takes records).
"""

from __future__ import annotations

from datetime import date
import json
import math
import sys

import pytest

from finstack_quant.analytics import AnalyticsError, constrained_least_squares, multi_factor_greeks
from finstack_quant.core.market_data import DiscountCurve
from finstack_quant.portfolio import (
    DurationCellTable,
    PortfolioError,
    cell_returns_from_curves,
    cell_returns_from_reference,
    excess_returns,
    factor_brinson_attribution,
    grid_attribution,
    grid_carino_link,
)

# Shared fixtures

_BASE_DATE = date(2024, 1, 1)


def _ref(duration: float, total_return: float) -> dict[str, float]:
    return {"duration": duration, "total_return": total_return}


def _lehman_b1_cells() -> list[dict[str, float]]:
    """Populated cells of Lehman Figure B-1 (May 1997 Treasury returns)."""
    cells = [
        (0.25, 0.0054),
        (0.75, 0.0059),
        (1.25, 0.0066),
        (1.75, 0.0071),
        (2.25, 0.0073),
        (2.75, 0.0075),
        (3.25, 0.0078),
        (3.75, 0.0078),
        (4.25, 0.0080),
        (4.75, 0.0092),
        (5.25, 0.0097),
        (5.75, 0.0103),
        (6.25, 0.0111),
        (6.75, 0.0105),
        (7.25, 0.0105),
        (9.25, 0.0110),
        (9.75, 0.0111),
        (10.25, 0.0111),
        (10.75, 0.0115),
        (11.25, 0.0118),
        (11.75, 0.0121),
        (12.25, 0.0116),
    ]
    return [_ref(d, r) for d, r in cells]


def _lehman_b1_table() -> DurationCellTable:
    return cell_returns_from_reference(
        _lehman_b1_cells(),
        "UST",
        {"width": 0.5},
    )


def _grid_config(start: str = "2025-01-01", end: str = "2025-04-01") -> dict[str, object]:
    return {
        "start": start,
        "end": end,
        "currency": "USD",
        "basis": {
            "portfolio_series_id": "PORT",
            "benchmark_series_id": "BENCH",
            "return_policy": "total_return",
            "valuation": "dirty settlement",
            "fx": "native USD",
            "fees": "net of fees",
        },
    }


def _gpos(cell: str, sector: str, weight: str, total_return: float) -> dict[str, float | str]:
    return {"cell": cell, "sector": sector, "weight": weight, "total_return": total_return}


def _grid_golden_portfolio() -> list[dict[str, float | str]]:
    return [
        _gpos("0.0-3.0", "GOVT", "0.20", 0.012),
        _gpos("0.0-3.0", "CORP", "0.20", 0.025),
        _gpos("3.0-6.0", "GOVT", "0.30", 0.028),
        _gpos("3.0-6.0", "CORP", "0.30", 0.045),
    ]


def _grid_golden_benchmark() -> list[dict[str, float | str]]:
    return [
        _gpos("0.0-3.0", "GOVT", "0.30", 0.010),
        _gpos("0.0-3.0", "CORP", "0.20", 0.020),
        _gpos("3.0-6.0", "GOVT", "0.25", 0.030),
        _gpos("3.0-6.0", "CORP", "0.25", 0.040),
    ]


def _factor_brinson_binary_input() -> dict[str, object]:
    """Paper Exhibits 1-2 (Jeet & Partani 2023), binary sector-indicator exposures."""
    return {
        "asset_ids": ["A", "B", "C"],
        "asset_returns": [0.05, 0.02, 0.01],
        # Rows: A -> Healthcare only, B -> Energy only, C -> Healthcare only.
        "exposures": [0.0, 1.0, 1.0, 0.0, 0.0, 1.0],
        "factor_names": ["Energy", "Healthcare"],
        "portfolio_weights": ["1.25", "-0.30", "0.05"],
        "benchmark_weights": ["0.60", "0.30", "0.10"],
    }


# cell_returns_from_reference tests


def test_cell_returns_from_reference_matches_rust_interpolation_golden() -> None:
    """Re-pins the Rust `cell_table_interpolates_interior_and_extrapolates_ends` golden."""
    reference = [_ref(0.25, 0.01), _ref(2.25, 0.05)]
    table = json.loads(cell_returns_from_reference(reference, "UST", {"width": 0.5}).to_json())

    assert table["base_label"] == "UST"
    assert len(table["cells"]) == 5
    assert table["cells"][1]["label"] == "0.5-1.0"
    returns = [c["base_return"] for c in table["cells"]]
    for got, want in zip(returns, [0.01, 0.02, 0.03, 0.04, 0.05], strict=True):
        assert got == pytest.approx(want, abs=1e-12)
    observed = [c["observed"] for c in table["cells"]]
    assert observed == [True, False, False, False, True]


def test_cell_returns_from_reference_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` names are the real keyword names."""
    reference = [_ref(0.25, 0.01), _ref(2.25, 0.05)]
    table = json.loads(
        cell_returns_from_reference(
            reference=reference,
            base_label="UST",
            config={"width": 0.5},
        ).to_json()
    )
    assert table["base_label"] == "UST"


def test_cell_returns_from_reference_rejects_malformed_json() -> None:
    """Text in either records argument is refused with ``TypeError``; it is never parsed."""
    with pytest.raises(TypeError, match="reference must be a list, a dict or a DataFrame, not a string"):
        cell_returns_from_reference("not json", "UST", {"width": 0.5}).to_json()
    with pytest.raises(TypeError, match="config must be a list, a dict or a DataFrame, not a string"):
        cell_returns_from_reference([_ref(1.0, 0.01)], "UST", "not json").to_json()


def test_cell_returns_from_reference_rejects_colliding_width_labels() -> None:
    """A width like 0.03 collides on the one-decimal label; the error names both."""
    reference = [_ref(0.1, 0.01)]
    with pytest.raises(PortfolioError) as exc_info:
        cell_returns_from_reference(reference, "UST", {"width": 0.03}).to_json()
    message = str(exc_info.value)
    assert "0.03" in message
    assert "0.1-0.1" in message


def test_cell_returns_from_reference_rejects_astronomically_large_duration() -> None:
    """FFI-level regression for the Minor-2 finding: a units mistake (e.g.

    days instead of years) producing an astronomically large `duration`
    must fail closed with a clear `PortfolioError`, not crash the process
    with a Rust panic ("capacity overflow") while allocating the duration
    grid. Re-pins the Rust `astronomically_large_duration_fails_closed_not_panics`
    fixture through the Python binding.
    """
    reference = [_ref(1e30, 0.01)]
    with pytest.raises(PortfolioError, match="sanity bound"):
        cell_returns_from_reference(reference, "UST", {"width": 1.0}).to_json()


def test_cell_returns_from_reference_denies_unknown_fields() -> None:
    """An unknown field on a ``ReferenceReturn`` entry fails closed."""
    bad_reference = [{"duration": 1.0, "total_return": 0.01, "surprise": 1.0}]
    with pytest.raises(ValueError, match=r"^invalid reference: unknown field `surprise`"):
        cell_returns_from_reference(bad_reference, "UST", {"width": 0.5})


# cell_returns_from_curves tests


def _flat_ust_curve() -> DiscountCurve:
    # 4% flat: matches the Rust `flat_curve_cell_returns_equal_pure_carry` fixture.
    knots = [
        (0.0, 1.0),
        (0.25, 0.99004983),
        (0.5, 0.98019867),
        (1.25, 0.95122942),
        (1.5, 0.94176453),
    ]
    return DiscountCurve(
        "UST", _BASE_DATE, knots, interp="monotone_convex", extrapolation="extend", day_count="act_365f"
    )


def test_cell_returns_from_curves_matches_rust_flat_curve_golden() -> None:
    """Re-pins the Rust `flat_curve_cell_returns_equal_pure_carry` golden."""
    curve = _flat_ust_curve()
    table = json.loads(cell_returns_from_curves(curve, curve, 0.25, 2.0, "UST", {"width": 1.0}).to_json())

    assert table["base_label"] == "UST"
    assert len(table["cells"]) == 2
    for cell in table["cells"]:
        assert cell["base_return"] == pytest.approx(0.01005017, abs=1e-6)
        assert cell["observed"] is True


def test_cell_returns_from_curves_distinguishes_start_and_end_curves() -> None:
    """`start` and `end` are not interchangeable: re-pins the Rust `rising_rates_hurt_the_longer_cell_more` golden.

    Uses genuinely different start/end curves (unlike the flat-curve golden
    above, where ``start == end`` and a ``start``/``end`` argument swap would
    be invisible). Start 4% flat, end 5% flat.
    """
    start = DiscountCurve(
        "UST",
        _BASE_DATE,
        [(0.0, 1.0), (0.5, 0.98019867), (1.5, 0.94176453)],
        interp="monotone_convex",
        extrapolation="extend",
        day_count="act_365f",
    )
    end = DiscountCurve(
        "UST",
        _BASE_DATE,
        [(0.0, 1.0), (0.25, 0.98757780), (1.25, 0.93941306)],
        interp="monotone_convex",
        extrapolation="extend",
        day_count="act_365f",
    )
    table = json.loads(cell_returns_from_curves(start, end, 0.25, 2.0, "UST", {"width": 1.0}).to_json())

    assert table["cells"][0]["base_return"] == pytest.approx(0.0075281983, abs=1e-8)
    assert table["cells"][1]["base_return"] == pytest.approx(-0.00249688, abs=1e-8)


def test_cell_returns_from_curves_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` names are the real keyword names."""
    curve = _flat_ust_curve()
    table = json.loads(
        cell_returns_from_curves(
            start=curve,
            end=curve,
            horizon_years=0.25,
            max_duration=2.0,
            base_label="UST",
            config={"width": 1.0},
        ).to_json()
    )
    assert len(table["cells"]) == 2


def test_cell_returns_from_curves_rejects_malformed_config_json() -> None:
    """Text for ``config`` is refused with ``TypeError``; it is never parsed."""
    curve = _flat_ust_curve()
    with pytest.raises(TypeError, match="config must be a list, a dict or a DataFrame, not a string"):
        cell_returns_from_curves(curve, curve, 0.25, 2.0, "UST", "not json").to_json()


def test_cell_returns_from_curves_rejects_cell_maturing_inside_period() -> None:
    """A cell whose midpoint sits inside the holding period fails closed."""
    knots = [(0.0, 1.0), (0.25, 0.99004983), (0.5, 0.98019867)]
    curve = DiscountCurve(
        "UST", _BASE_DATE, knots, interp="monotone_convex", extrapolation="extend", day_count="act_365f"
    )
    with pytest.raises(PortfolioError, match="mature"):
        cell_returns_from_curves(curve, curve, 0.25, 0.5, "UST", {"width": 0.25}).to_json()


def test_cell_returns_from_curves_denies_unknown_config_fields() -> None:
    """An unknown field on ``CellConfig`` fails closed."""
    curve = _flat_ust_curve()
    with pytest.raises(ValueError, match=r"^invalid config: unknown field `surprise`"):
        cell_returns_from_curves(curve, curve, 0.25, 2.0, "UST", {"width": 1.0, "surprise": 1.0})


# excess_returns tests


def test_excess_returns_matches_lehman_figure_b2_golden() -> None:
    """Reproduces Dynkin, Hyman & Vankudre (1998), Figure B-2 exactly."""
    table = _lehman_b1_table()
    positions = [
        {"id": "Colombia", "weight": "0.2", "duration": 5.16, "total_return": 0.0225},
        {"id": "RiteAid", "weight": "0.2", "duration": 6.71, "total_return": 0.0172},
        {"id": "NewsAM", "weight": "0.2", "duration": 9.58, "total_return": 0.0182},
        {"id": "Delta", "weight": "0.2", "duration": 9.81, "total_return": 0.0102},
        {"id": "Quebec", "weight": "0.2", "duration": 11.08, "total_return": 0.0185},
    ]
    result = json.loads(excess_returns(positions, table).to_json())

    expected = [0.0128, 0.0067, 0.0071, -0.0009, 0.0067]
    for got, want in zip(result["positions"], expected, strict=True):
        assert got["excess_return"] == pytest.approx(want, abs=1e-12)
    assert result["positions"][0]["cell"] == "5.0-5.5"
    assert result["portfolio_excess_return"] == pytest.approx(0.00648, abs=1e-12)
    assert result["portfolio_total_return"] == pytest.approx(0.01732, abs=1e-12)
    assert result["portfolio_base_return"] == pytest.approx(0.01084, abs=1e-12)


def test_excess_returns_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` names are the real keyword names."""
    table = _lehman_b1_table()
    positions = [{"id": "Colombia", "weight": "1.0", "duration": 5.16, "total_return": 0.0225}]
    result = json.loads(excess_returns(positions=positions, table=table).to_json())
    assert result["positions"][0]["id"] == "Colombia"


def test_excess_returns_rejects_malformed_json() -> None:
    """Text in either argument is refused with ``TypeError``; it is never parsed."""
    table = _lehman_b1_table()
    with pytest.raises(TypeError, match="positions must be a list, a dict or a DataFrame, not a string"):
        excess_returns("not json", table).to_json()
    positions = [{"id": "A", "weight": "1.0", "duration": 1.0, "total_return": 0.01}]
    with pytest.raises(TypeError, match="table must be a list, a dict or a DataFrame, not a string"):
        excess_returns(positions, "not json").to_json()


def test_excess_returns_rejects_duration_outside_table_range() -> None:
    """A position duration outside the table's covered range names the position."""
    table = _lehman_b1_table()
    positions = [{"id": "X", "weight": "1.0", "duration": 99.0, "total_return": 0.01}]
    with pytest.raises(PortfolioError, match="X"):
        excess_returns(positions, table).to_json()


def test_excess_returns_validates_inbound_cell_table_structure() -> None:
    """Hand-built tables are validated before any duration lookup."""
    positions = [{"id": "P", "weight": "1.0", "duration": 0.75, "total_return": 0.03}]
    overlapping = {
        "base_label": "CUSTOM",
        "cells": [
            {"label": "first", "lower": 0.0, "upper": 1.0, "base_return": 0.01, "observed": True},
            {"label": "second", "lower": 0.5, "upper": 1.5, "base_return": 0.02, "observed": True},
        ],
    }
    with pytest.raises(PortfolioError, match=r"cell\[1\].*overlaps"):
        excess_returns(positions, overlapping).to_json()


@pytest.mark.parametrize(
    ("labels", "expected"),
    [
        (["", "long"], r"cell\[0\].*non-empty"),
        (["duplicate", "duplicate"], r"cell\[1\].*unique"),
    ],
)
def test_excess_returns_rejects_invalid_inbound_cell_labels(labels: list[str], expected: str) -> None:
    """Inbound cell labels are non-empty and unique before duration lookup."""
    positions = [{"id": "P", "weight": "1.0", "duration": 0.25, "total_return": 0.03}]
    table = {
        "base_label": "CUSTOM",
        "cells": [
            {"label": labels[0], "lower": 0.0, "upper": 1.0, "base_return": 0.01, "observed": True},
            {"label": labels[1], "lower": 1.0, "upper": 2.0, "base_return": 0.02, "observed": True},
        ],
    }

    with pytest.raises(PortfolioError, match=expected):
        excess_returns(positions, table).to_json()


def test_excess_returns_denies_unknown_position_fields() -> None:
    """An unknown field on an ``ExcessReturnPosition`` entry fails closed."""
    table = _lehman_b1_table()
    bad_positions = [{"id": "A", "weight": "1.0", "duration": 1.0, "total_return": 0.01, "surprise": 1.0}]
    with pytest.raises(ValueError, match=r"^invalid positions: unknown field `surprise`"):
        excess_returns(bad_positions, table)


# grid_attribution tests


def test_grid_attribution_matches_hand_derived_golden() -> None:
    """Re-pins the Rust `grid_attribution_matches_hand_derived_golden` fixture."""
    result = json.loads(grid_attribution(_grid_golden_portfolio(), _grid_golden_benchmark(), _grid_config()).to_json())

    assert result["portfolio_return"] == pytest.approx(0.0293, abs=1e-12)
    assert result["benchmark_return"] == pytest.approx(0.0245, abs=1e-12)
    assert result["active_return"] == pytest.approx(0.0048, abs=1e-12)
    assert result["total_curve"] == pytest.approx(0.0021, abs=1e-12)
    assert result["total_sector"] == pytest.approx(0.0004, abs=1e-12)
    assert result["total_selection"] == pytest.approx(0.0023, abs=1e-12)
    reconstructed = result["total_curve"] + result["total_sector"] + result["total_selection"]
    assert reconstructed == pytest.approx(result["active_return"], abs=1e-12)


def test_grid_attribution_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` names are the real keyword names."""
    result = json.loads(
        grid_attribution(
            portfolio=_grid_golden_portfolio(),
            benchmark=_grid_golden_benchmark(),
            config=_grid_config(),
        ).to_json()
    )
    assert result["active_return"] == pytest.approx(0.0048, abs=1e-12)


def test_grid_attribution_rejects_malformed_json() -> None:
    """Text in either argument is refused with ``TypeError``; it is never parsed."""
    cfg = _grid_config()
    with pytest.raises(TypeError, match="portfolio must be a list, a dict or a DataFrame, not a string"):
        grid_attribution("not json", _grid_golden_benchmark(), cfg).to_json()
    with pytest.raises(TypeError, match="benchmark must be a list, a dict or a DataFrame, not a string"):
        grid_attribution(_grid_golden_portfolio(), "not json", cfg).to_json()


def test_grid_attribution_rejects_zero_net_weight_bucket() -> None:
    """A bucket netting to exactly zero weight fails closed, naming bucket and side."""
    portfolio = [
        _gpos("0.0-3.0", "GOVT", "0.5", 0.01),
        _gpos("0.0-3.0", "GOVT", "-0.5", 0.02),
        _gpos("0.0-3.0", "CORP", "1.0", 0.03),
    ]
    benchmark = [_gpos("0.0-3.0", "CORP", "1.0", 0.025)]

    with pytest.raises(PortfolioError) as exc_info:
        grid_attribution(portfolio, benchmark, _grid_config()).to_json()
    message = str(exc_info.value)
    assert "0.0-3.0" in message
    assert "GOVT" in message
    assert "Portfolio" in message


def test_grid_attribution_rejects_near_zero_net_weight_bucket() -> None:
    """FFI-level regression for the whole-branch review's Important-1 finding.

    Re-pins the Rust `near_zero_net_weight_bucket_fails_closed_before_rate_blows_up`
    fixture through the Python binding: a benchmark cell "X" holding GOVT
    +0.5@2% and CORP -(0.5 - eps)@1% nets to `eps`, not `0.0`. An
    exact-equality-only guard would let this through and
    `weighted_return / weight` would then blow up without bound as `eps`
    shrinks. `eps=1e-8` (ratio ~1e-8, far below the 1e-6 relative bound)
    must be rejected, naming the cell and side.
    """
    portfolio = [_gpos("X", "GOVT", "0.5", 0.018), _gpos("Y", "GOVT", "0.5", 0.02)]
    benchmark = [
        _gpos("X", "GOVT", "0.5", 0.02),
        _gpos("X", "CORP", "-0.49999999", 0.01),
        _gpos("Y", "GOVT", "0.99999999", 0.015),
    ]

    with pytest.raises(PortfolioError) as exc_info:
        grid_attribution(portfolio, benchmark, _grid_config()).to_json()
    message = str(exc_info.value)
    assert "bucket 'X'" in message
    assert "Benchmark" in message


def test_grid_attribution_rejects_approximate_weights() -> None:
    """Weights must sum exactly to 1; 1.0000005 is rejected."""
    portfolio = [_gpos("0.0-3.0", "GOVT", "0.5000005", 0.01), _gpos("3.0-6.0", "CORP", "0.5", 0.02)]
    benchmark = [_gpos("0.0-3.0", "GOVT", "0.5", 0.01), _gpos("3.0-6.0", "CORP", "0.5", 0.02)]
    with pytest.raises(PortfolioError):
        grid_attribution(portfolio, benchmark, _grid_config())


def test_grid_attribution_denies_unknown_position_fields() -> None:
    """An unknown field on a ``GridPosition`` entry fails closed."""
    bad_portfolio = [{**_grid_golden_portfolio()[0], "surprise": 1.0}]
    with pytest.raises(ValueError, match=r"^invalid portfolio: unknown field `surprise`"):
        grid_attribution(bad_portfolio, _grid_golden_benchmark(), _grid_config())


# grid_carino_link tests


def _grid_golden_period_json(start: str = "2025-01-01", end: str = "2025-04-01") -> str:
    return grid_attribution(_grid_golden_portfolio(), _grid_golden_benchmark(), _grid_config(start, end)).to_json()


def test_grid_carino_link_reconstructs_compounded_active_return() -> None:
    """Re-pins the Rust `linked_effects_reconstruct_compounded_active_return` fixture."""
    p1 = json.loads(_grid_golden_period_json("2025-01-01", "2025-04-01"))
    p2 = json.loads(_grid_golden_period_json("2025-04-01", "2025-07-01"))
    linked = json.loads(grid_carino_link([p1, p2]).to_json())

    assert linked["portfolio_return_compounded"] == pytest.approx(0.05945849, abs=1e-8)
    assert linked["benchmark_return_compounded"] == pytest.approx(0.04960025, abs=1e-8)

    total = linked["linked_curve"] + linked["linked_sector"] + linked["linked_selection"]
    geometric_active = linked["portfolio_return_compounded"] - linked["benchmark_return_compounded"]
    assert linked["active_return_compounded"] == pytest.approx(geometric_active, abs=1e-12)
    assert total == pytest.approx(geometric_active, abs=1e-12)

    # Carino smoothing must not be a no-op: arithmetic != geometric active return.
    arithmetic_active = 2.0 * 0.0048
    assert abs(arithmetic_active - geometric_active) > 1e-6

    # Scale recomputed independently from the Carino formula, matching the Rust
    # test's own recomputation rather than a value pulled from the code under
    # test. Pins each linked total against its per-period effect x scale, which
    # also catches a linked_sector/linked_selection swap (0.0004 != 0.0023).
    k = (math.log(1.0293) - math.log(1.0245)) / 0.0048
    kk = (math.log(1.05945849) - math.log(1.04960025)) / (0.05945849 - 0.04960025)
    scale = k / kk
    assert linked["linked_curve"] == pytest.approx(2.0 * scale * 0.0021, abs=1e-10)
    assert linked["linked_sector"] == pytest.approx(2.0 * scale * 0.0004, abs=1e-10)
    assert linked["linked_selection"] == pytest.approx(2.0 * scale * 0.0023, abs=1e-10)
    assert len(linked["periods"]) == 2


def test_grid_carino_link_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` name is the real keyword name."""
    p1 = json.loads(_grid_golden_period_json("2025-01-01", "2025-04-01"))
    p2 = json.loads(_grid_golden_period_json("2025-04-01", "2025-07-01"))
    linked = json.loads(grid_carino_link(periods=[p1, p2]).to_json())
    assert len(linked["periods"]) == 2


def test_grid_carino_link_rejects_malformed_json() -> None:
    """Text is refused with ``TypeError``; it is never parsed."""
    with pytest.raises(TypeError, match="periods must be a list, a dict or a DataFrame, not a string"):
        grid_carino_link("not json").to_json()


def test_grid_carino_link_rejects_empty_periods() -> None:
    """An empty periods array fails closed, naming the requirement."""
    with pytest.raises(PortfolioError, match="at least one period"):
        grid_carino_link([]).to_json()


def test_grid_carino_link_rejects_inconsistent_period_contract() -> None:
    """Finite but tampered returns/effects fail before Carino scaling."""
    period = json.loads(_grid_golden_period_json())

    bad_active = {**period, "active_return": period["active_return"] + 0.001}
    with pytest.raises(ValueError, match="disagrees with its source observations"):
        grid_carino_link([bad_active]).to_json()

    bad_total = {**period, "total_selection": period["total_selection"] + 0.001}
    with pytest.raises(ValueError, match="disagrees with its source observations"):
        grid_carino_link([bad_total]).to_json()


def test_grid_carino_link_denies_unknown_period_fields() -> None:
    """An unknown top-level field on a ``GridAttributionResult`` period fails closed."""
    period = json.loads(_grid_golden_period_json())
    bad_period = {**period, "surprise": 1.0}
    with pytest.raises(ValueError, match=r"^invalid periods: unknown field `surprise`"):
        grid_carino_link([bad_period])


# factor_brinson_attribution tests


def test_factor_brinson_attribution_matches_binary_golden() -> None:
    """Re-pins the Rust `binary_factors_reproduce_brinson_fachler_exactly` golden."""
    input_data = _factor_brinson_binary_input()
    f_b = [0.02, 0.31 / 7.0]
    result = json.loads(factor_brinson_attribution(input_data, f_b).to_json())

    assert result["active_return"] == pytest.approx(0.02, abs=1e-12)
    assert result["allocation"] == pytest.approx(0.0145714285714286, abs=1e-12)
    assert result["selection"] == pytest.approx(0.0054285714285714, abs=1e-12)
    assert result["allocation"] + result["selection"] == pytest.approx(result["active_return"], abs=1e-12)


def test_factor_brinson_attribution_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` names are the real keyword names."""
    input_data = _factor_brinson_binary_input()
    result = json.loads(factor_brinson_attribution(input=input_data, factor_returns=[0.02, 0.31 / 7.0]).to_json())
    assert result["allocation"] == pytest.approx(0.0145714285714286, abs=1e-12)


def test_factor_brinson_attribution_rejects_malformed_json() -> None:
    """Text for ``input`` is refused with ``TypeError``; it is never parsed."""
    with pytest.raises(TypeError, match="input must be a list, a dict or a DataFrame, not a string"):
        factor_brinson_attribution("not json", [0.02, 0.01]).to_json()


def test_factor_brinson_attribution_rejects_incomplete_factor_returns() -> None:
    """`factor_returns` that fail the completeness condition fail closed."""
    input_data = {
        "asset_ids": ["A", "B", "C"],
        "asset_returns": [0.05, 0.02, 0.01],
        "exposures": [1.2, -0.8, 0.5, 1.2, -0.7, 0.7],
        "factor_names": ["Energy", "Healthcare"],
        "portfolio_weights": ["1.25", "-0.30", "0.05"],
        "benchmark_weights": ["0.60", "0.30", "0.10"],
    }
    with pytest.raises(PortfolioError, match="constrained_least_squares"):
        factor_brinson_attribution(input_data, [0.05, 0.01]).to_json()


def test_factor_brinson_attribution_denies_unknown_input_fields() -> None:
    """An unknown field on ``FactorBrinsonInput`` fails closed."""
    bad_input = {**_factor_brinson_binary_input(), "surprise": 1.0}
    with pytest.raises(ValueError, match=r"^invalid input: unknown field `surprise`"):
        factor_brinson_attribution(bad_input, [0.02, 0.31 / 7.0])


# analytics constrained_least_squares tests


def test_constrained_least_squares_matches_binary_golden() -> None:
    """Re-pins the Rust `binary_factor_case_matches_hand_closed_form` golden."""
    exposures = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0]
    f = constrained_least_squares(exposures, 2, [0.05, 0.02, 0.01], [0.6, 0.3, 0.1])

    assert f[0] == pytest.approx(0.0289552239, abs=1e-9)
    assert f[1] == pytest.approx(0.0404477612, abs=1e-9)


def test_constrained_least_squares_accepts_keyword_arguments() -> None:
    """The advertised ``text_signature`` names are the real keyword names."""
    f = constrained_least_squares(
        exposures=[0.0, 1.0, 1.0, 0.0, 0.0, 1.0],
        n_factors=2,
        returns=[0.05, 0.02, 0.01],
        weights=[0.6, 0.3, 0.1],
    )
    assert f[0] == pytest.approx(0.0289552239, abs=1e-9)


def test_constrained_least_squares_documents_integer_conversion_errors() -> None:
    """The host-language integer contract names its pre-Rust failures."""
    doc = constrained_least_squares.__doc__ or ""
    assert "positive integer" in doc
    assert "TypeError" in doc
    assert "OverflowError" in doc

    with pytest.raises(TypeError):
        constrained_least_squares([], 1.5, [], [])
    with pytest.raises(OverflowError):
        constrained_least_squares([], -1, [], [])


def test_constrained_least_squares_rejects_orthogonal_weights() -> None:
    """`w` orthogonal to the constraint direction cannot be restored: fails closed."""
    with pytest.raises(AnalyticsError, match=r"(?i)constraint"):
        constrained_least_squares([1.0, -1.0], 1, [0.02, 0.01], [0.5, 0.5])


def test_constrained_least_squares_returns_ols_when_constraint_is_already_met() -> None:
    """A degenerate correction direction is harmless when OLS already closes."""
    f = constrained_least_squares([1.0, -1.0], 1, [0.02, -0.02], [0.5, 0.5])
    assert f == pytest.approx([0.02], abs=1e-15)


def test_constrained_least_squares_maps_overflowing_dimensions() -> None:
    """A valid Python ``usize`` that overflows the matrix product stays a domain error."""
    with pytest.raises(AnalyticsError, match=r"(?i)dimension"):
        constrained_least_squares([], sys.maxsize + 1, [0.02, 0.01], [0.5, 0.5])


def test_constrained_least_squares_rejects_dimension_mismatch() -> None:
    """A weights vector of the wrong length fails closed, naming the mismatch."""
    x = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0]
    with pytest.raises(AnalyticsError, match=r"(?i)dimension"):
        constrained_least_squares(x, 2, [0.05, 0.02, 0.01], [0.6, 0.4])


def test_constrained_least_squares_preserves_active_constraint_with_zero_loading() -> None:
    """Active constraint refinement and underflow check preserve exact zero loadings."""
    f_subnormal = constrained_least_squares(
        [1.0, 1e-320, 1.0, 2e-320, 1.0, 3e-320],
        2,
        [1e-320, 4e-320, 2e-320],
        [1.0, 0.0, 0.0],
    )
    assert f_subnormal[0] == 0.0
    assert f_subnormal[1] == pytest.approx(1.0, abs=1e-12)

    f_large = constrained_least_squares(
        [1e308, 1.0, 1e308, 2.0, 1e308, 3.0],
        2,
        [0.01, 0.04, 0.02],
        [1.0, 0.0, 0.0],
    )
    assert f_large[0] == 0.0
    assert f_large[1] == pytest.approx(0.01, abs=1e-14)


def test_multi_factor_greeks_accepts_noisy_subnormal_zero_intercept_and_rejects_underflow() -> None:
    """Noisy overdetermined subnormal OLS succeeds while genuine underflow fails closed."""
    fit = multi_factor_greeks(
        [2e-320, 1e-320, 2e-320, 5e-320],
        [[1e-320, 2e-320, 3e-320, 4e-320]],
        1.0,
        "excess",
    )
    assert fit.alpha == 0.0
    assert fit.betas[0] == pytest.approx(1.0, abs=1e-12)
    assert fit.r_squared == pytest.approx(5.0 / 9.0, abs=1e-12)

    with pytest.raises(RuntimeError, match=r"(?i)underflowed"):
        constrained_least_squares(
            [1e-305, 0.0, 1e-305, 0.0, 0.0, 1e308],
            2,
            [1e-305, 3e-305, 1e-320],
            [1.0, 0.0, 0.0],
        )


# End-to-end: constrained_least_squares feeding factor_brinson_attribution


def test_constrained_factor_returns_satisfy_factor_brinson_completeness() -> None:
    """The intended workflow: fit `f_b` then feed it into factor-Brinson attribution.

    Uses the continuous-exposure fixture from the Rust
    `continuous_factors_match_hand_derived_estimator_output` test, fitting
    `f_b` with `constrained_least_squares` against *benchmark* weights (as
    the Rust module docs require for the completeness condition) rather than
    hand-copying the rounded literal.
    """
    exposures = [1.2, -0.8, 0.5, 1.2, -0.7, 0.7]
    returns = [0.05, 0.02, 0.01]
    benchmark_weights = [0.60, 0.30, 0.10]
    benchmark_weights_wire = ["0.60", "0.30", "0.10"]
    f_b = constrained_least_squares(exposures, 2, returns, benchmark_weights)

    input_data = {
        "asset_ids": ["A", "B", "C"],
        "asset_returns": returns,
        "exposures": exposures,
        "factor_names": ["Energy", "Healthcare"],
        "portfolio_weights": ["1.25", "-0.30", "0.05"],
        "benchmark_weights": benchmark_weights_wire,
    }
    result = json.loads(factor_brinson_attribution(input_data, f_b).to_json())

    assert result["allocation"] + result["selection"] == pytest.approx(result["active_return"], abs=1e-12)
