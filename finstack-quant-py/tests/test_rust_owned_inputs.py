"""Inputs whose defaults and validation belong to Rust, not to the Python binding.

Each case was a binding that invented a default, skipped a Rust check, or
accepted on one path what Rust rejects on another.
"""

from __future__ import annotations

from decimal import Decimal
import json
import pickle

import pytest

from finstack_quant import statements
from finstack_quant.calibration import VolQuote
from finstack_quant.core.market_data import VolSurface
from finstack_quant.models import liquidity, volatility
from finstack_quant.portfolio import Portfolio
from finstack_quant.statements_analytics import (
    CorporateDcfRequest,
    DcfInputs,
    DcfOptions,
    DcfProjection,
    EquityBridge,
    StatementValuationCut,
    TerminalValueSpec,
    evaluate_dcf,
)


def test_metadata_keeps_json_like_strings_literal() -> None:
    model = statements.ModelBuilder("metadata").periods("2025Q1..Q1", "2025Q1")
    model.value("revenue", [("2025Q1", 100.0)])
    book = Portfolio.builder("metadata", "USD", "2025-01-01")
    metadata = {"ticker": "123", "description": '{"active":true}', "nested": {"value": "null"}}

    for key, value in metadata.items():
        model.with_meta(key, value)
        book.meta(key, value)

    with pytest.raises(ValueError, match="non-finite"):
        model.with_meta("invalid", float("nan"))
    with pytest.raises(ValueError, match="non-finite"):
        book.meta("invalid", {"rate": float("inf")})

    assert json.loads(model.build().to_json())["meta"] == metadata
    assert book.build().meta == metadata


def test_contractual_spreads_keep_fractional_basis_points() -> None:
    from finstack_quant.cashflows.builder import FloatingRateSpec
    from finstack_quant.core.types import Bps, Rate

    def rate_spec(spread_bp: object) -> FloatingRateSpec:
        return FloatingRateSpec(
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp=spread_bp,
            gearing="1",
            gearing_includes_spread=True,
            reset_lag_days=2,
            compounding="simple",
        )

    spread = Decimal("25.125")
    assert rate_spec(spread).spread_bp == spread
    assert rate_spec("25.125").spread_bp == spread
    assert rate_spec(Rate(0.0025125)).spread_bp == spread
    assert rate_spec(Bps(25)).spread_bp == Decimal(25)
    assert rate_spec(0).spread_bp == Decimal(0)
    with pytest.raises(TypeError, match="bool"):
        rate_spec(True)
    with pytest.raises(ValueError, match="Non-finite value"):
        rate_spec(float("inf"))


def _dcf_model() -> statements.FinancialModelSpec:
    from finstack_quant.core.money import Money

    builder = statements.ModelBuilder("dcf")
    builder.periods("2025..2026").source_snapshot("dcf-test-forecast")
    builder.value_money("ufcf", [("2025", Money(100.0, "USD")), ("2026", Money(110.0, "USD"))])
    builder.with_meta("currency", "USD")
    return builder.build()


def test_exit_multiple_requires_a_literal_metric_or_statement_metric_node() -> None:
    assert "terminal_metric" not in json.loads(TerminalValueSpec.exit_multiple(9.0).to_json())
    cut = StatementValuationCut("2025-01-01", "2025-01-01", "USD")
    projection = DcfProjection(terminal_date="2026-12-31")

    def price(terminal: TerminalValueSpec) -> float:
        request = CorporateDcfRequest(
            cut=cut,
            inputs=DcfInputs(wacc=0.10, terminal_value=terminal),
            options=DcfOptions(equity_bridge=EquityBridge(total_debt=0.0, cash=0.0)),
            projection=projection,
        )
        return evaluate_dcf(_dcf_model(), request).terminal_value_pv.amount

    # 1,080 terminal proceeds, discounted 729 ACT/365.25 days at 10%.
    assert price(TerminalValueSpec.exit_multiple(9.0, 120.0)) == pytest.approx(892.9114163018659, abs=1e-8)
    for terminal in (TerminalValueSpec.exit_multiple(9.0), TerminalValueSpec.exit_multiple(9.0, 0.0)):
        with pytest.raises(ValueError, match="terminal_metric"):
            price(terminal)


@pytest.mark.parametrize(
    "build",
    [
        lambda **kw: VolQuote.swaption_vol("S", "2027-05-08", "2032-05-08", 0.04, 0.20, **kw),
        lambda **kw: VolQuote.cap_floor_vol("C", "2027-05-08", 0.04, 0.20, include_first_coupon=False, **kw),
    ],
)
def test_vol_quote_type_is_required(build) -> None:  # noqa: ANN001
    # The quote type decides whether 0.20 is a 20% Black vol or a 2000bp normal vol.
    with pytest.raises(TypeError):
        build()
    black = json.loads(build(quote_type="black_lognormal").to_json())
    assert next(iter(black.values()))["quote_type"] == "black_lognormal"


def test_vol_quote_optional_fields_take_the_rust_authoring_defaults() -> None:
    swaption = json.loads(VolQuote.swaption_vol("S", "2027-05-08", "2032-05-08", 0.04, 0.0072, "normal").to_json())
    assert swaption["swaption_vol"]["convention"] == "USD"
    cap = json.loads(
        VolQuote.cap_floor_vol(
            "C",
            "2027-05-08",
            0.04,
            0.0072,
            quote_type="normal",
            include_first_coupon=False,
        ).to_json()
    )
    assert cap["cap_floor_vol"]["is_cap"] is True


def test_liquidity_profile_validates_source_fields_in_rust() -> None:
    fields = {
        "instrument_id": "X",
        "bid": 99.9,
        "ask": 100.1,
        "avg_daily_volume": 1e6,
        "spread_volatility": None,
    }
    with pytest.raises(ValueError, match="observation_days"):
        liquidity.LiquidityProfile(**fields)
    explicit = liquidity.LiquidityProfile(**fields, observation_days=20)
    assert explicit.relative_spread_volatility is None
    assert pickle.loads(pickle.dumps(explicit)) == explicit  # noqa: S301
    for key, value in [("mid", 100), ("spread_volatility_kind", "absolute"), ("instrument_id", " X")]:
        with pytest.raises(ValueError, match=key):
            liquidity.LiquidityProfile(**(fields | {key: value}), observation_days=20)
        with pytest.raises(ValueError, match=key):
            liquidity.LiquidityProfile.from_json(json.dumps(json.loads(explicit.to_json()) | {key: value}))


def test_calendar_check_uses_only_its_explicit_total_variance_tolerance() -> None:
    strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
    expiries = [0.5, 1.0]
    # Total variance at K=100 falls by 5e-8 between the two expiries: a minor
    # calendar-spread arbitrage that a 1e-6 tolerance would hide.
    rows = [[0.30, 0.25, 0.20, 0.25, 0.30], [0.29, 0.245, 0.14142117946050373, 0.245, 0.29]]
    surface = VolSurface(
        "CALENDAR",
        expiries,
        strikes,
        rows,
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    config = {"forward_prices": [100.0, 100.0], "total_variance_abs_tol": 1e-10}
    strict = volatility.check_surface(surface, config)
    relaxed = volatility.check_surface(surface, config | {"total_variance_abs_tol": 1e-6})
    assert strict.counts_by_type == {"calendar_spread": 1}
    assert not relaxed.violations
    with pytest.raises(ValueError, match=r"unknown field .*tolerance"):
        volatility.check_surface(surface, config | {"tolerance": 1e-10})


def test_per_position_metric_json_rejects_unknown_metric_ids() -> None:
    from finstack_quant.portfolio import PerPositionMetric

    assert json.loads(PerPositionMetric.from_json('{"metric":"dv01"}').to_json()) == {"metric": "dv01"}
    # An unknown id used to deserialize as a custom metric and solve to a zero objective.
    for bad in ("bogus", "bucketed_dv01::USD-OIS::10y"):
        with pytest.raises(ValueError, match="Unknown metric"):
            PerPositionMetric.from_json(json.dumps({"metric": bad}))
        with pytest.raises(ValueError, match="Unknown metric"):
            PerPositionMetric.metric(bad)
