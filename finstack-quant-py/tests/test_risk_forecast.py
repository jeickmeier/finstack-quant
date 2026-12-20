"""Independent forecast and DCF controls through public Python entry points."""

from __future__ import annotations

from typing import TYPE_CHECKING

import pytest

from finstack_quant import statements as s, statements_analytics as sa
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import price_instrument

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import InstrumentEnvelope


def _forecast(base: float, spec: s.ForecastSpec) -> s.StatementResult:
    builder = s.ModelBuilder("test")
    builder.periods("2025Q1..Q3" if str(spec.method) == "log_normal" else "2025Q1..Q4", "2025Q1")
    builder.value_scalar("price", [("2025Q1", base)])
    builder.forecast("price", spec)
    return s.Evaluator().evaluate(builder.build())


# Independent signed cube roots in Statements finance_forecast_regressions.rs.
@pytest.mark.parametrize(
    ("base", "target", "q2", "q3"),
    [
        (1e-200, 1e200, 2.154434690031884e-67, 4.641588833612779e66),
        (1e200, 1e-200, 4.641588833612779e66, 2.154434690031884e-67),
        (-1e200, -1e-200, -4.641588833612779e66, -2.154434690031884e-67),
    ],
)
def test_geometric_fade(base: float, target: float, q2: float, q3: float) -> None:
    result = _forecast(base, s.ForecastSpec.fade_to_target(target, "geometric"))
    assert result.get("price", "2025Q1") == base
    for period, expected in (("2025Q2", q2), ("2025Q3", q3)):
        value = result.get("price", period)
        assert value is not None
        assert abs(value - expected) < 1e-10 * abs(expected)
    assert result.get("price", "2025Q4") == target


def test_exponential_fade() -> None:
    # Start at -60 and halve the remaining gap to 100 every quarter.
    spec = s.ForecastSpec.from_json(
        '{"method":"fade_to_target","params":{"target":100,"shape":"exponential","half_life":1}}'
    )
    result = _forecast(-60.0, spec)
    for period, expected in (("2025Q2", 20.0), ("2025Q3", 60.0), ("2025Q4", 80.0)):
        value = result.get("price", period)
        assert value is not None
        assert abs(value - expected) < 1e-12


def test_lognormal_forecast_levels_and_seed_replay() -> None:
    # Independent c1/v1 PCG64 Box-Muller levels, Statements money_integration_tests.rs.
    spec = s.ForecastSpec.log_normal(11.5, 0.15, 42)
    first = _forecast(100_000.0, spec)
    replay = _forecast(100_000.0, spec)
    for period, expected in (("2025Q2", 10169306148.191387), ("2025Q3", 1080855626631144.8)):
        value = first.get("price", period)
        assert value is not None
        assert abs(value - expected) < 1e-13 * expected
        assert replay.get("price", period) == value
    # Zero dispersion and log(2) drift double the unit starting level.
    deterministic = _forecast(1.0, s.ForecastSpec.log_normal(0.6931471805599453, 0.0, 42))
    assert deterministic.get("price", "2025Q2") == 2.0
    assert deterministic.get("price", "2025Q3") == 4.0


def test_forecast_domain_and_range() -> None:
    for base in (-100.0, 0.0):
        with pytest.raises(ValueError, match="non-zero and share the same sign"):
            _forecast(base, s.ForecastSpec.fade_to_target(50.0, "geometric"))
        with pytest.raises(ValueError, match="strictly positive base value"):
            _forecast(base, s.ForecastSpec.log_normal(11.5, 0.15, 42))
    with pytest.raises(ValueError, match="geometric shape needs non-zero levels"):
        _forecast(50.0, s.ForecastSpec.fade_to_target(0.0, "geometric"))
    with pytest.raises(ValueError, match="exponential shape needs a 'half_life'"):
        _forecast(-60.0, s.ForecastSpec.fade_to_target(100.0, "exponential"))
    for drift in (-1000.0, 1000.0):
        with pytest.raises(ValueError, match=r"not finite and strictly positive at period .*year: 2025, index: 2"):
            _forecast(1.0, s.ForecastSpec.log_normal(drift, 0.0, 42))


def test_corporate_dcf_tiny_wacc_reporting() -> None:
    builder = s.ModelBuilder("dcf")
    builder.periods("2025..2026")
    builder.source_snapshot("qualified-dcf-forecast")
    builder.with_meta("currency", "USD")
    builder.value_money("ufcf", [("2025", Money(100.0, "USD")), ("2026", Money(110.0, "USD"))])
    request = sa.CorporateDcfRequest(
        cut=sa.StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
        inputs=sa.DcfInputs(wacc=1e-16, terminal_value=sa.TerminalValueSpec.exit_multiple(8.0, 999.0)),
        projection=sa.DcfProjection(terminal_date="2026-12-31"),
        options=sa.DcfOptions(equity_bridge=sa.EquityBridge(total_debt=25.0, cash=0.0)),
    )
    # Offline 120-digit Decimal, exact binary64 WACC. Discount each receipt
    # and the 7992 exit value by (1+wacc)^(-days/365.25), with 364 and 729 days.
    result = sa.evaluate_dcf(builder.build(), request)
    assert result.wacc == 1e-16
    expected_rows = (
        ("2025", "2025-12-31", 100.0, 0.9965776865160849, 0.9999999999999999, 99.99999999999999),
        ("2026", "2026-12-31", 110.0, 1.995893223819302, 0.9999999999999998, 109.99999999999997),
    )
    fields = ("period_id", "date", "free_cash_flow", "discount_years", "discount_factor", "present_value")
    for row, expected in zip(result.periods, expected_rows, strict=True):
        assert tuple(row[field] for field in fields) == expected
    assert result.terminal_discount_years == 1.995893223819302
    # One binary64 step on the summed explicit PV and the rounded money fields.
    assert result.pv_explicit is not None
    assert abs(result.pv_explicit.amount - 209.99999999999997) < 3e-14
    assert abs(result.terminal_value_pv.amount - 7991.999999999998) < 1e-12
    assert abs(result.enterprise_value.amount - 8201.999999999998) < 2e-12
    assert abs(result.equity_value.amount - 8176.999999999998) < 1e-12


def _equity_dcf(wacc: float, terminal: str) -> InstrumentEnvelope:
    return {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "discounted_cash_flow",
            "spec": {
                "id": "TEST-DCF-GORDON",
                "currency": "USD",
                "flows": [
                    ("2025-04-01", {"amount": "15", "currency": "USD"}),
                    ("2026-01-01", {"amount": "85", "currency": "USD"}),
                ],
                "wacc": wacc,
                "terminal_value": {"type": "gordon_growth", "stable_growth_rate": 0.02},
                "valuation_date": "2025-01-01",
                "forecast_timing": {"kind": "midpoints", "period_starts": ["2025-01-01", "2025-04-01"]},
                "terminal_date": terminal,
                "normalized_annual_fcff": {"amount": "120", "currency": "USD"},
                "equity_bridge": {},
                "attributes": {},
            },
        },
    }


def test_equity_dcf_asymmetric_midpoints() -> None:
    # Equity DCF tests.rs midpoint worksheet, independently evaluated at 120
    # decimal digits. Receipts at days 45 and 227.5, Gordon value at day 365.
    market = MarketContext()
    for wacc, equity, terminal in (
        (0.08, 1984.8683910690415, 1888.9883924374133),
        (0.0801, 1981.5459940594137, 1885.670837269767),
        (0.0799, 1988.2018981881306, 1892.3170569947492),
    ):
        result = price_instrument(
            _equity_dcf(wacc, "2026-01-01"),
            market,
            "2025-01-01",
            metrics=["enterprise_value", "terminal_value_pv", "equity_value"],
        )
        assert str(result.value.currency) == "USD"
        assert abs(result.value.amount - equity) < 1e-9
        assert abs(result.metrics["enterprise_value"] - equity) < 1e-9
        assert abs(result.metrics["equity_value"] - equity) < 1e-9
        assert abs(result.metrics["terminal_value_pv"] - terminal) < 1e-9
    with pytest.raises(
        ValueError, match="DCF terminal date must be after valuation and at or after the final forecast"
    ):
        price_instrument(_equity_dcf(0.08, "2025-12-31"), market, "2025-01-01")
