"""Library calls that replace the third round of notebook workarounds (curves, schedules, models, loans)."""

from __future__ import annotations

import datetime

import pytest

from finstack_quant.cashflows.builder import FloatingRateSpec
from finstack_quant.core.dates import Schedule
from finstack_quant.core.market_data import ForwardCurve
from finstack_quant.models.correlation import CopulaSpec, RecoverySpec
from finstack_quant.models.monte_carlo import simulate_paths, strong_error_table
from finstack_quant.models.volatility import SviParams
from finstack_quant.valuations.instruments import RevolvingCredit, TermLoan


def test_forward_curve_rate_change_table_reports_both_rates_and_basis() -> None:
    # Flat continuous curves over one Act/365F year: expm1(0.04) and expm1(0.05).
    ois = ForwardCurve.flat("OIS", "2025-01-02", 0.04, "act_365f")
    sofr = ForwardCurve.flat("SOFR", "2025-01-02", 0.05, "act_365f")
    table = ois.rate_change_table(sofr, periods=[("2025-01-02", "2026-01-02")], day_count="act_365f").to_pandas()
    assert list(table.columns) == ["start", "end", "rate", "moved_rate", "rate_change_bp"]
    assert table["rate"].iloc[0] == pytest.approx(0.040810774192388224, abs=1e-12)
    assert table["moved_rate"].iloc[0] == pytest.approx(0.05127109637602404, abs=1e-12)
    assert table["rate_change_bp"].iloc[0] == pytest.approx(104.60322183635816, abs=1e-8)


def test_schedule_distinct_payment_dates_drop_adjustment_collisions() -> None:
    daily = (
        Schedule
        .builder("2025-01-03", "2025-01-08")
        .frequency("1D")
        .stub_rule("none")
        .grid("natural")
        .adjust_with("following", "nyse")
        .build()
    )
    assert daily.distinct_payment_dates == [
        datetime.date(2025, 1, 6),
        datetime.date(2025, 1, 7),
        datetime.date(2025, 1, 8),
    ]


def test_conditional_curves_hold_other_factors_fixed() -> None:
    # Student-t df 5, PD 5%, rho 0.30 at (Z, W) = (0, 1): independent reference 0.008010353692515487.
    student = CopulaSpec.student_t(5.0).build()
    curve = student.conditional_default_curve(0.05, factor_values=[0.0], other_factors=[1.0], correlation=0.30)
    assert curve == pytest.approx([0.008010353692515487], abs=1e-10)
    assert CopulaSpec.gaussian().build().conditional_default_curve(0.5, [0.0], [], 0.3) == [0.5]
    recovery = RecoverySpec.constant(0.4).build()
    assert recovery.conditional_recovery_curve(market_factors=[-2.0, 0.0]) == [0.4, 0.4]


def test_svi_smile_table_reads_each_strike_at_its_log_moneyness() -> None:
    # At the forward: w = 0.06, vol = sqrt(0.06), g = 1.24619375 (closed form).
    table = SviParams(0.04, 0.1, -0.3, 0.0, 0.2).smile_table(strikes=[100.0], forward=100.0, t=1.0).to_pandas()
    assert table["log_moneyness"].iloc[0] == 0.0
    assert table["vol"].iloc[0] == pytest.approx(0.2449489742783178, abs=1e-15)
    assert table["durrleman_g"].iloc[0] == pytest.approx(1.24619375, abs=1e-12)


def test_strong_error_table_matches_each_pair_of_runs() -> None:
    def spec(scheme: str, num_steps: int) -> dict[str, object]:
        return {
            "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
            "scheme": scheme,
            "initial_state": [100.0],
            "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": num_steps},
            "num_paths": 64,
            "seed": "7",
        }

    table = strong_error_table(spec("euler", 4), schemes=["euler", "default"], steps=[4, 16], factor=0).to_pandas()
    assert table["num_steps"].tolist() == [4, 16]
    assert table["default"].tolist() == [0.0, 0.0]
    for row, num_steps in enumerate([4, 16]):
        exact = simulate_paths(spec("default", num_steps))
        assert table["euler"].iloc[row] == simulate_paths(spec("euler", num_steps)).strong_error(exact, 0)


def test_loan_rates_are_typed_and_round_trip_into_builders() -> None:
    floating = TermLoan.example_floating_with_ddtl()
    assert isinstance(floating.rate, FloatingRateSpec)
    rebuilt = floating.to_builder().rate(floating.rate).build()
    assert rebuilt.rate.spread_bp == floating.rate.spread_bp
    revolver = RevolvingCredit.example()
    assert isinstance(revolver.rate, (float, FloatingRateSpec))
    assert revolver.to_builder().rate(revolver.rate).build().to_json() == revolver.to_json()
