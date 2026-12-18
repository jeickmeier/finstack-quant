"""Portfolio Brinson-Fachler binding tests."""

from __future__ import annotations

import json

import pandas as pd
import pytest


def _period(
    wp_a: float,
    wb_a: float,
    wp_b: float,
    wb_b: float,
    rp_a: float,
    rb_a: float,
    rp_b: float,
    rb_b: float,
) -> list[dict[str, float | str]]:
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


def test_brinson_fachler_binding_reconstructs_active_return() -> None:
    """The Python binding exposes Brinson-Fachler attribution as JSON."""
    from finstack_quant.portfolio import brinson_fachler

    result = json.loads(brinson_fachler(_period(0.60, 0.40, 0.40, 0.60, 0.08, 0.06, 0.01, 0.03)).to_json())

    # Brinson-Fachler worksheet. Effects below are decimal returns,
    # ordered allocation, selection, interaction and total by sector.
    assert result["portfolio_return"] == pytest.approx(0.052, abs=1e-12)
    assert result["benchmark_return"] == pytest.approx(0.042, abs=1e-12)
    assert result["total_excess_return"] == pytest.approx(0.010, abs=1e-12)
    assert [result["total_allocation"], result["total_selection"], result["total_interaction"]] == pytest.approx(
        [0.006, -0.004, 0.008], abs=1e-12
    )
    for sector, expected in zip(
        result["sectors"], [(0.0036, 0.008, 0.004, 0.0156), (0.0024, -0.012, 0.004, -0.0056)], strict=True
    ):
        assert [sector[k] for k in ("allocation", "selection", "interaction", "total")] == pytest.approx(
            expected, abs=1e-12
        )
    assert [sector["sector"] for sector in result["sectors"]] == ["A", "B"]


def test_carino_link_links_precomputed_results_not_raw_sectors() -> None:
    """``carino_link`` binds Rust ``carino_link`` (precomputed period results)."""
    from finstack_quant.portfolio import brinson_fachler, carino_link

    periods = [
        _period(0.70, 0.50, 0.30, 0.50, 0.10, 0.06, 0.04, 0.05),
        _period(0.60, 0.50, 0.40, 0.50, 0.02, 0.03, -0.01, 0.00),
    ]
    typed_periods = [brinson_fachler(sectors) for sectors in periods]
    results = [json.loads(period.to_json()) for period in typed_periods]
    linked = carino_link(results)
    typed_json = carino_link(typed_periods).to_json()
    assert linked.to_json() == typed_json

    result = json.loads(typed_json)
    # Log-linked sector worksheet on period returns 8.2% vs 5.5%,
    # then 0.8% vs 1.5%. Tolerance accommodates the Carino log ratios.
    assert result["portfolio_return_compounded"] == pytest.approx(0.090656, abs=1e-15)
    assert result["benchmark_return_compounded"] == pytest.approx(0.070825, abs=1e-15)
    assert [result[k] for k in ("linked_allocation", "linked_selection", "linked_interaction")] == pytest.approx(
        [0.005228245158636377, 0.004487942619210513, 0.010114812222153127], abs=1e-12
    )
    for sector, expected in zip(
        result["linked_sectors"],
        [
            (0.0026141225793181884, 0.014887486587296666, 0.0070234222063205835, 0.02452503137293544),
            (0.0026141225793181884, -0.010399543968086154, 0.0030913900158325435, -0.004694031372935422),
        ],
        strict=True,
    ):
        assert [sector[k] for k in ("allocation", "selection", "interaction", "total")] == pytest.approx(
            expected, abs=1e-12
        )
    assert [sector["sector"] for sector in result["linked_sectors"]] == ["A", "B"]

    with pytest.raises(TypeError, match="periods must be a list, a dict or a DataFrame, not a string"):
        carino_link(json.dumps(results))
    with pytest.raises(ValueError, match=r"^invalid periods: invalid type: map, expected a sequence"):
        carino_link(periods)


def test_brinson_linked_reconstructs_compounded_active_return() -> None:
    """``brinson_linked`` attributes raw sector periods and links them in one call."""
    from finstack_quant.portfolio import (
        CarinoLinkedAttribution,
        PortfolioError,
        brinson_fachler,
        brinson_linked,
        carino_link,
    )

    periods = [
        _period(0.70, 0.50, 0.30, 0.50, 0.10, 0.06, 0.04, 0.05),
        _period(0.60, 0.50, 0.40, 0.50, 0.02, 0.03, -0.01, 0.00),
        _period(0.40, 0.55, 0.60, 0.45, -0.03, -0.02, 0.05, 0.01),
    ]
    report = brinson_linked(periods)
    assert isinstance(report, CarinoLinkedAttribution)

    # Extend the two-period worksheet with 1.8% vs -0.65%.
    assert report.portfolio_return_compounded == pytest.approx(0.110287808, abs=1e-15)
    assert report.benchmark_return_compounded == pytest.approx(0.0638646375, abs=1e-15)
    assert [report.linked_allocation, report.linked_selection, report.linked_interaction] == pytest.approx(
        [0.010121620356199769, 0.01802307363298167, 0.018278476510818566], abs=1e-12
    )
    for sector, expected in zip(
        report.linked_sectors,
        [
            (0.004817641330495738, 0.009028779541069164, 0.008684846339022775, 0.022531267210587676),
            (0.00530397902570403, 0.008994294091912507, 0.009593630171795792, 0.02389190328941233),
        ],
        strict=True,
    ):
        assert [sector[k] for k in ("allocation", "selection", "interaction", "total")] == pytest.approx(
            expected, abs=1e-12
        )
    for period, expected in zip(
        report.periods,
        [
            (0.082, 0.055, 0.002, 0.015, 0.010),
            (0.008, 0.015, 0.003, -0.010, 0.0),
            (0.018, -0.0065, 0.0045, 0.0125, 0.0075),
        ],
        strict=True,
    ):
        assert [
            period[k]
            for k in (
                "portfolio_return",
                "benchmark_return",
                "total_allocation",
                "total_selection",
                "total_interaction",
            )
        ] == pytest.approx(expected, abs=1e-12)
    assert len(report.periods) == 3

    reference = carino_link([brinson_fachler(p) for p in periods])
    assert report.to_json() == reference.to_json()
    assert brinson_linked(json.loads(json.dumps(periods))).to_json() == report.to_json()
    labels = ["late", "early", "middle"]
    # First appearance sets period order even when rows from two periods interleave.
    rows = [
        {**period[sector], "period": label}
        for sector in range(2)
        for label, period in zip(labels, periods, strict=True)
    ]
    assert brinson_linked(pd.DataFrame(rows)).to_json() == report.to_json()
    with pytest.raises(TypeError, match="periods must be a list, a dict or a DataFrame, not a string"):
        brinson_linked(json.dumps(periods))

    bad = _period(0.60, 0.50, 0.40, 0.50, 0.02, 0.03, -0.01, 0.00)
    bad[0]["portfolio_weight"] = 0.9
    with pytest.raises(PortfolioError, match="period 1"):
        brinson_linked([periods[0], bad])
    with pytest.raises(PortfolioError, match="at least one period"):
        brinson_linked([])
    with pytest.raises(ValueError, match=r"^invalid periods: unknown field `bogus`"):
        brinson_linked([[{**periods[0][0], "bogus": 1.0}]])
