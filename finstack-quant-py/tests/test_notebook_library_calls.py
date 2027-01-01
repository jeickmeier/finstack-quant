"""Library calls that replace notebook arithmetic.

Curve changes, cashflow totals, typed bond coupons, path statistics,
correlation matrices and futures-option shifts. Expected values are fixed by hand from the inputs, as each test's comment states.
"""

from __future__ import annotations

import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, HazardCurve
from finstack_quant.core.money import Money
from finstack_quant.models.correlation import cholesky_psd, nearest_correlation
from finstack_quant.models.monte_carlo import simulate_paths
from finstack_quant.valuations.instruments import (
    Bond,
    InstrumentCashflowEnvelope,
    InterestRateFutureOption,
)
from tests._bond_factory import make_fixed_bond


def test_discount_rate_change_table_reads_moved_less_base_in_bp() -> None:
    # Flat 4% to flat 4.25% continuous: every zero and forward rises 25 bp.
    before = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
    after = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.0425, "act_365f")
    table = before.rate_change_table(moved=after, times=[1.0, 5.0], compounding="continuous").to_pandas()
    assert list(table.columns) == ["t", "zero_rate_change_bp", "forward_rate_change_bp"]
    assert table["zero_rate_change_bp"].tolist() == pytest.approx([25.0, 25.0], abs=1e-9)
    assert table["forward_rate_change_bp"].tolist() == pytest.approx([25.0, 25.0], abs=1e-9)


def test_hazard_rate_change_table_reads_moved_less_base_in_bp() -> None:
    # Flat 2% to flat 2.1% intensity: +10 bp at every time.
    before = HazardCurve.flat("ACME", "2025-01-15", 0.02, 0.4, "act_365f")
    after = HazardCurve.flat("ACME", "2025-01-15", 0.021, 0.4, "act_365f")
    table = before.rate_change_table(moved=after, times=[0.5, 4.0]).to_pandas()
    assert table["hazard_rate_change_bp"].tolist() == pytest.approx([10.0, 10.0], abs=1e-9)
    with pytest.raises(ValueError, match="strictly increasing"):
        before.rate_change_table(after, [2.0, 1.0])


def _flow(date: str, kind: str, amount: float, pv: float) -> str:
    return (
        f'{{"date": "{date}", "amount": {amount}, "currency": "USD", "kind": "{kind}",'
        f' "native_amount": {{"amount": "{amount}", "currency": "USD"}},'
        ' "accrual_factor": 0.0, "year_fraction": 1.0, "rate": null, "discount_factor": 1.0,'
        f' "discount_curve_id": "USD-OIS", "native_pv": {{"amount": "{pv}", "currency": "USD"}}, "pv": {pv}}}'
    )


def test_cashflow_totals_by_kind_follow_first_appearance() -> None:
    # Two fees (10 + 5 cash, 9.5 + 4.5 PV), one draw and one repayment.
    flows = ", ".join([
        _flow("2025-04-15", "notional", -100.0, -99.0),
        _flow("2025-07-15", "fee", 10.0, 9.5),
        _flow("2025-10-15", "fee", 5.0, 4.5),
        _flow("2026-01-15", "notional", 100.0, 96.0),
    ])
    envelope = InstrumentCashflowEnvelope.from_json(
        '{"instrument_id": "TL", "currency": "USD", "model": "discounting", "as_of": "2025-01-15",'
        ' "discount_curve_id": "USD-OIS", "flows": [' + flows + '], "total_pv": 11.0,'
        ' "reconciles_with_base_value": true}'
    )
    totals = envelope.totals_by_kind().to_pandas()
    assert totals["kind"].tolist() == ["notional", "fee"]
    assert totals["amount"].tolist() == [0.0, 15.0]
    assert totals["pv"].tolist() == [-3.0, 14.0]
    assert totals["count"].tolist() == [2, 2]


def test_bond_fixed_coupon_is_typed() -> None:
    bond = make_fixed_bond("NOTE", Money(1_000_000, "USD"), 0.0425, "2024-03-15", "2028-03-15", "none", "USD-OIS")
    coupon = bond.fixed_coupon
    assert coupon is not None
    assert float(coupon.rate) == 0.0425
    assert bond.floating_coupon is None
    assert Bond.example_floating().fixed_coupon is None
    assert Bond.example_floating().floating_coupon is not None


def test_path_statistics_report_running_lows_and_quantiles() -> None:
    # Zero-volatility Brownian motion with drift -1 from 0.5: every path is
    # 0.5 - t, so at t = 1 the value is -0.5 on all paths and every path has
    # gone below zero; the running low is the last value.
    paths = simulate_paths({
        "process": {"type": "brownian", "mu": -1.0, "sigma": 0.0},
        "scheme": "exact",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [0.5],
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 2},
        "num_paths": 4,
        "seed": "1",
    })
    stats = paths.statistics(quantiles=[0.5]).to_pandas()
    assert stats["time"].tolist() == [0.0, 0.5, 1.0]
    assert stats["mean"].tolist() == pytest.approx([0.5, 0.0, -0.5], abs=1e-12)
    assert stats["q50"].tolist() == pytest.approx([0.5, 0.0, -0.5], abs=1e-12)
    assert stats["share_below_zero_to_date"].tolist()[-1] == 1.0
    assert stats["min_to_date"].tolist()[-1] == pytest.approx(-0.5, abs=1e-12)
    with pytest.raises(ValueError, match="quantile"):
        paths.statistics([1.5])


def test_correlation_matrices_return_rows() -> None:
    # [[1, 0.6], [0.6, 1]] is already valid; its factor is [[1, 0], [0.6, 0.8]].
    repaired = nearest_correlation(
        [[1.0, 0.6], [0.6, 1.0]],
        2,
        {
            "tolerance": 1e-12,
            "max_iterations": 200,
            "eigen_epsilon": 1e-15,
            "eigen_max_iterations": 1000,
            "pivot_tolerance": 1e-10,
            "max_distance": 0.25,
        },
    )
    assert repaired == [pytest.approx([1.0, 0.6]), pytest.approx([0.6, 1.0])]
    factor = cholesky_psd(repaired, 2, 0.0)
    assert factor == [pytest.approx([1.0, 0.0]), pytest.approx([0.6, 0.8])]


def test_future_option_rate_shift_moves_the_stored_price() -> None:
    # The example carries -0.01 price points per bp: +50 bp lowers the price by 0.5.
    option = InterestRateFutureOption.example()
    shifted = option.rate_shifted(shift_bp=50.0)
    before, after = option.to_dict()["terms"], shifted.to_dict()["terms"]
    assert before["futures_price"] - after["futures_price"] == pytest.approx(0.5, abs=1e-12)
    assert after["strike"] == before["strike"]


def test_facility_projection_totals_match_the_dated_table() -> None:
    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.valuations.instruments import AssetBackedFacility

    facility = AssetBackedFacility.example()
    as_of = facility.closing_date
    projection = facility.project(MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f")), as_of)
    dated = projection.to_pandas().drop(columns="date")
    totals = projection.totals().to_pandas()
    assert list(totals.columns) == list(dated.columns)
    # Column totals are the dated rows' sum (an identity on production output).
    for column in dated.columns:
        assert totals[column].iloc[0] == pytest.approx(dated[column].sum(), rel=1e-12, abs=1e-6)
    assert totals["principal"].iloc[0] == pytest.approx(projection.facility.total_principal.amount, rel=1e-12)


def test_merton_path_statistics_share_the_path_table() -> None:
    from finstack_quant.models.credit import SimulatedPaths

    # Two fixed paths 100 -> 110 and 100 -> 90: terminal mean 100, running low 90.
    paths = SimulatedPaths.from_json(
        '{"times": [0.0, 1.0], "asset_values": [100.0, 110.0, 100.0, 90.0], "num_paths": 2, "num_steps": 1,'
        '"seed":"42","stream":"7","antithetic":false}'
    )
    stats = paths.statistics(quantiles=[0.5]).to_pandas()
    assert stats["factor"].tolist() == ["asset_value", "asset_value"]
    assert stats["mean"].tolist() == [100.0, 100.0]
    assert stats["min_to_date"].tolist() == [100.0, 90.0]
    assert stats["count"].tolist() == [2, 2]


def test_estimate_panel_groups_runs_by_path_count() -> None:
    from finstack_quant.models.monte_carlo import MoneyEstimate, estimate_panel

    def run(mean: float, stderr: float, paths: int) -> MoneyEstimate:
        lo, hi = mean - 1.96 * stderr, mean + 1.96 * stderr
        return MoneyEstimate.from_json(
            json.dumps({
                "sampling": {"type": "independent"},
                "mean": {"amount": repr(mean), "currency": "USD"},
                "stderr": stderr,
                "ci_95": [{"amount": repr(lo), "currency": "USD"}, {"amount": repr(hi), "currency": "USD"}],
                "num_paths": paths,
                "num_simulated_paths": paths,
                "std_dev": None,
            })
        )

    # 100-path runs at 1 and 3 spread by sqrt(2) with RMS error 1 against 2;
    # the 400-path runs at 2 and 2 do not spread at all.
    runs = [run(1.0, 0.5, 100), run(2.0, 0.25, 400), run(3.0, 0.5, 100), run(2.0, 0.25, 400)]
    panel = estimate_panel(estimates=runs, reference=2.0).to_pandas()
    assert panel["num_paths"].tolist() == [100, 400]
    assert panel["mean_stderr"].tolist() == [0.5, 0.25]
    assert panel["estimate_std_dev"].tolist() == pytest.approx([2.0**0.5, 0.0])
    assert panel["rms_error"].tolist() == [1.0, 0.0]
