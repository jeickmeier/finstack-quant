"""Portfolio Brinson-Fachler binding tests."""

from __future__ import annotations

import json
import math

import pandas as pd
import pytest


def _basis() -> dict[str, str]:
    return {
        "portfolio_series_id": "PORT",
        "benchmark_series_id": "BENCH",
        "return_policy": "total_return",
        "valuation": "eod",
        "fx": "USD",
        "fees": "gross",
    }


def _cfg(start: str = "2025-01-01", end: str = "2025-04-01") -> dict[str, object]:
    return {
        "start": start,
        "end": end,
        "currency": "USD",
        "basis": _basis(),
    }


def _period(
    wp_a: str,
    wb_a: str,
    wp_b: str,
    wb_b: str,
    rp_a: float | None,
    rb_a: float | None,
    rp_b: float | None,
    rb_b: float | None,
) -> list[dict[str, float | str | None]]:
    return [
        {
            "sector": "A",
            "portfolio_weight": wp_a,
            "benchmark_weight": wb_a,
            "portfolio_return": rp_a,
            "benchmark_return": rb_a,
        },
        {
            "sector": "B",
            "portfolio_weight": wp_b,
            "benchmark_weight": wb_b,
            "portfolio_return": rp_b,
            "benchmark_return": rb_b,
        },
    ]


def test_brinson_fachler_binding_matches_reference_and_rejects_approximate_weights() -> None:
    """The Python binding enforces exact decimal weights and matches -110 bp reference."""
    from finstack_quant.portfolio import PortfolioError, brinson_fachler

    # Reference -110 bp -> -10 bp allocation, -160 bp selection, +60 bp interaction.
    sectors = _period("0.7", "0.5", "0.3", "0.5", 0.044, 0.045, 0.019, 0.050)
    result = json.loads(brinson_fachler(sectors, _cfg()).to_json())

    assert result["total_allocation"] == pytest.approx(-0.0010, abs=1e-15)
    assert result["total_selection"] == pytest.approx(-0.0160, abs=1e-15)
    assert result["total_interaction"] == pytest.approx(0.0060, abs=1e-15)
    assert result["total_excess_return"] == pytest.approx(-0.0110, abs=1e-15)
    assert [sector["sector"] for sector in result["sectors"]] == ["A", "B"]

    # Reject approximate 1.0000005 weight.
    bad = [
        {
            "sector": "A",
            "portfolio_weight": "1.0000005",
            "benchmark_weight": "1",
            "portfolio_return": 0.20,
            "benchmark_return": 0.20,
        }
    ]
    with pytest.raises(PortfolioError, match="sum"):
        brinson_fachler(bad, _cfg())


def test_carino_link_links_precomputed_results_not_raw_sectors() -> None:
    """``carino_link`` binds Rust ``carino_link`` (precomputed period results)."""
    from finstack_quant.portfolio import brinson_fachler, carino_link

    p1 = _period("0.7", "0.5", "0.3", "0.5", 0.10, 0.06, 0.04, 0.05)
    p2 = _period("0.6", "0.5", "0.4", "0.5", 0.02, 0.03, -0.01, 0.00)
    c1 = _cfg("2025-01-01", "2025-04-01")
    c2 = _cfg("2025-04-01", "2025-07-01")

    typed_periods = [brinson_fachler(p1, c1), brinson_fachler(p2, c2)]
    results = [json.loads(period.to_json()) for period in typed_periods]
    linked = carino_link(results)
    typed_json = carino_link(typed_periods).to_json()
    assert linked.to_json() == typed_json

    result = json.loads(typed_json)
    reconstructed = result["linked_allocation"] + result["linked_selection"] + result["linked_interaction"]
    assert reconstructed == pytest.approx(result["active_return_compounded"], abs=1e-12)
    assert [sector["sector"] for sector in result["linked_sectors"]] == ["A", "B"]

    with pytest.raises(TypeError, match="periods must be a list, a dict or a DataFrame, not a string"):
        carino_link(json.dumps(results))
    with pytest.raises(ValueError, match=r"^Validation error: invalid periods:"):
        carino_link([p1, p2])


def test_brinson_linked_reconstructs_compounded_active_return() -> None:
    """``brinson_linked`` attributes raw sector periods and links them in one call."""
    from finstack_quant.portfolio import (
        CarinoLinkedAttribution,
        PortfolioError,
        brinson_fachler,
        brinson_linked,
        carino_link,
    )

    c1 = _cfg("2025-01-01", "2025-04-01")
    c2 = _cfg("2025-04-01", "2025-07-01")
    c3 = _cfg("2025-07-01", "2025-10-01")
    s1 = _period("0.7", "0.5", "0.3", "0.5", 0.10, 0.06, 0.04, 0.05)
    s2 = _period("0.6", "0.5", "0.4", "0.5", 0.02, 0.03, -0.01, 0.00)
    s3 = _period("0.4", "0.55", "0.6", "0.45", -0.03, -0.02, 0.05, 0.01)

    sources = [
        {"config": c1, "sectors": s1},
        {"config": c2, "sectors": s2},
        {"config": c3, "sectors": s3},
    ]
    report = brinson_linked(sources)
    assert isinstance(report, CarinoLinkedAttribution)

    growth_p = growth_b = 1.0
    for sectors in (s1, s2, s3):
        growth_p *= 1.0 + sum(float(s["portfolio_weight"]) * float(s["portfolio_return"]) for s in sectors)
        growth_b *= 1.0 + sum(float(s["benchmark_weight"]) * float(s["benchmark_return"]) for s in sectors)
    active = growth_p - growth_b
    assert report.active_return_compounded == pytest.approx(active, abs=1e-12)
    linked = report.linked_allocation + report.linked_selection + report.linked_interaction
    assert linked == pytest.approx(active, abs=1e-12)
    assert sum(s["total"] for s in report.linked_sectors) == pytest.approx(active, abs=1e-12)
    assert len(report.periods) == 3

    reference = carino_link([brinson_fachler(s, c) for s, c in zip((s1, s2, s3), (c1, c2, c3), strict=True)])
    assert report.to_json() == reference.to_json()
    assert brinson_linked(json.loads(json.dumps(sources))).to_json() == report.to_json()
    assert brinson_linked([s1, s2, s3], configs=[c1, c2, c3]).to_json() == report.to_json()

    labels = ["late", "early", "middle"]
    rows = [
        {**period[sector], "period": label}
        for sector in range(2)
        for label, period in zip(labels, (s1, s2, s3), strict=True)
    ]
    assert (
        brinson_linked(pd.DataFrame(rows), configs={"late": c1, "early": c2, "middle": c3}).to_json()
        == report.to_json()
    )

    with pytest.raises(TypeError, match="periods must be a list, a dict or a DataFrame, not a string"):
        brinson_linked(json.dumps(sources))

    bad = _period("0.9", "0.5", "0.3", "0.5", 0.02, 0.03, -0.01, 0.00)
    with pytest.raises(PortfolioError, match="period 1"):
        brinson_linked([sources[0], {"config": c2, "sectors": bad}])
    with pytest.raises(PortfolioError, match="at least one period"):
        brinson_linked([])
    with pytest.raises(ValueError, match=r"^Validation error: invalid periods: unknown field `bogus`"):
        brinson_linked([{"config": c1, "sectors": [{**s1[0], "bogus": 1.0}]}])

    # Equal growth preserves exact offsetting ±ln(2) effects.
    ln_p1 = {
        "config": _cfg("2025-01-01", "2025-02-01"),
        "sectors": _period("1", "0", "0", "1", 1.0, None, None, 0.0),
    }
    ln_p2 = {
        "config": _cfg("2025-02-01", "2025-03-01"),
        "sectors": _period("0", "0", "1", "1", None, None, -0.5, 0.0),
    }
    ln_report = brinson_linked([ln_p1, ln_p2])
    assert ln_report.active_return_compounded == 0.0
    assert ln_report.linked_interaction == pytest.approx(math.log(2.0), abs=1e-14)
    assert ln_report.linked_selection == pytest.approx(-math.log(2.0), abs=1e-14)
