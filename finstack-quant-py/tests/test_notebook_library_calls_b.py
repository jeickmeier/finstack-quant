"""Library calls that replace notebook-side reshaping: scenario tables, scenario P&L risk, factor config."""

from __future__ import annotations

import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.margin import CsaSpec
from finstack_quant.models.factor import FactorCovarianceMatrix, FactorDefinition, FactorModelConfig, MarketMapping
from finstack_quant.portfolio import Portfolio, Position, historical_risk_source, scenario_pnl
from finstack_quant.scenarios import CurveKind, OperationSpec, ScenarioSpec, TenorMatchMode, apply_scenario
from finstack_quant.valuations.instruments import Equity

AS_OF = "2025-01-15"


def _equity_book() -> tuple[Portfolio, MarketContext]:
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))
        .insert_price("ACME-SPOT", 100.0, "USD")
    )
    stock = (
        Equity
        .builder()
        .id("ACME")
        .ticker("ACME")
        .currency("USD")
        .quantity(1.0)
        .spot_id("ACME-SPOT")
        .discount_curve_id("USD-OIS")
        .build()
    )
    return Portfolio.builder("book", "USD", AS_OF).position(Position("acme", stock, 10)).build(), market


def test_historical_risk_source_and_total_return_from_a_scenario_batch() -> None:
    book, market = _equity_book()
    days = [
        ScenarioSpec(f"day-{n}", [OperationSpec.equity_price_pct(["ACME-SPOT"], move)])
        for n, move in enumerate([-2.0, 1.0])
    ]
    batch = scenario_pnl(book, days, market)
    # Ten shares at USD 100: USD 1,000 held; -2% loses 20 and +1% gains 10.
    assert batch[0].pnl.base_value == pytest.approx(1_000.0, abs=1e-9)
    assert batch[0].pnl.total == pytest.approx(-20.0, abs=1e-9)
    assert batch[0].pnl.total_return() == pytest.approx(-0.02, abs=1e-12)
    source = historical_risk_source(batch=batch, position_ids=["acme"])
    assert source.kind == "historical"
    [row] = json.loads(source.to_json())["pnls"]
    assert row == pytest.approx([-20.0, 10.0], abs=1e-9)
    with pytest.raises(ValueError, match="NOT-HELD"):
        historical_risk_source(batch, ["NOT-HELD"])
    with pytest.raises(ValueError, match="at least one scenario"):
        historical_risk_source([], ["acme"])


def test_operations_and_shocks_tables() -> None:
    spec = ScenarioSpec(
        "twist",
        [
            OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0),
            OperationSpec.curve_node_bp(
                CurveKind.DISCOUNT, "USD-OIS", [("2Y", -10.0), ("10Y", 15.0)], TenorMatchMode.INTERPOLATE
            ),
        ],
    )
    columns = ("step", "kind", "target", "tenor", "value", "unit")
    ops = [tuple(row[c] for c in columns) for row in spec.to_operations_table().to_records()]
    assert ops == [
        (1, "curve_parallel_bp", "USD-OIS", None, 25.0, "bp"),
        (2, "curve_node_bp", "USD-OIS", "2Y", -10.0, "bp"),
        (2, "curve_node_bp", "USD-OIS", "10Y", 15.0, "bp"),
    ]
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))
    parallel = ScenarioSpec("up", [OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0)])
    shocks = apply_scenario(parallel, market, AS_OF).report.to_shocks_table().to_pandas()
    assert shocks[["scope", "target_kind", "target_id", "curve_kind", "shape", "value", "unit"]].values.tolist() == [
        ["market", "curve", "USD-OIS", "discount", "uniform", 25.0, "bp"]
    ]


def test_structured_credit_assumptions_operation_is_typed_and_validated() -> None:
    from finstack_quant.cashflows.builder import DefaultModelSpec, RecoveryModelSpec

    op = OperationSpec.structured_credit_assumptions(
        default_spec=DefaultModelSpec.constant_cdr(0.05), recovery_spec=RecoveryModelSpec.constant(0.25, 6)
    )
    assert op.kind == "structured_credit_assumptions"
    assert op.mutates_instruments()
    wire = json.loads(op.to_json())
    assert set(wire) == {"kind", "default_spec", "recovery_spec"}
    with pytest.raises(ValueError, match="at least one of"):
        ScenarioSpec("empty", [OperationSpec.structured_credit_assumptions()])


def test_factor_model_config_from_typed_parts() -> None:
    rates = FactorDefinition("usd_ois", "rates", MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"))
    matching = {"mapping_table": [{"factor_id": "usd_ois", "attribute_filter": {}, "dependency_filter": {}}]}
    config = FactorModelConfig(
        factors=[rates],
        covariance=FactorCovarianceMatrix(["usd_ois"], [[10_000.0]]),
        matching=matching,
        risk_measure="volatility",
        horizon_years=1.0,
        bump_config={"rates_bp": 1.0},
    )
    assert config.factor_ids == ["usd_ois"]
    assert FactorModelConfig.from_json(config.to_json()).to_json() == config.to_json()
    with pytest.raises(ValueError, match="covariance factor ids"):
        FactorModelConfig(
            [rates],
            FactorCovarianceMatrix(["other"], [[1.0]]),
            matching,
            risk_measure="variance",
            horizon_years=1.0,
            bump_config={"rates_bp": 1.0},
        )


def test_margin_presets_take_their_collateral_curve() -> None:
    assert CsaSpec.usd_regulatory(collateral_curve_id="USD-SOFR-OIS").collateral_curve_id == "USD-SOFR-OIS"
    assert CsaSpec.eur_regulatory("EUR-ESTR").collateral_curve_id == "EUR-ESTR"
    with pytest.raises(TypeError):
        CsaSpec.usd_regulatory()  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="collateral curve"):
        CsaSpec.usd_regulatory("")


def test_im_collateral_result_to_pandas() -> None:
    row = CsaSpec.usd_regulatory("USD-OIS").apply_im_terms(60_000_000.0, 2_000_000.0).to_pandas().iloc[0]
    # USD 50m regulatory IM threshold, zero IM MTA: 10m required, 8m to post.
    assert (row.required_collateral, row.transfer, row.currency) == (10_000_000.0, 8_000_000.0, "USD")


def test_market_history_from_typed_scenarios_matches_its_wire_form() -> None:
    from finstack_quant.valuations.instruments import MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType

    factor = RiskFactorType.discount_rate("USD-OIS", 5.0, [2.0, 5.0, 10.0])
    typed = MarketHistory(AS_OF, [MarketScenario("2025-01-14", [RiskFactorShift(factor=factor, shift=0.001)])])
    wire = {
        "date": "2025-01-14",
        "shifts": [
            {
                "factor": {
                    "type": "discount_rate",
                    "curve_id": "USD-OIS",
                    "tenor_years": 5.0,
                    "grid_years": [2.0, 5.0, 10.0],
                },
                "shift": 0.001,
            }
        ],
    }
    assert typed.to_json() == MarketHistory(AS_OF, [wire]).to_json()
    assert json.loads(RiskFactorType.fx_spot("EUR", "USD").to_json()) == {
        "type": "fx_spot",
        "base": "EUR",
        "quote": "USD",
    }
    with pytest.raises(ValueError, match="frozen"):
        MarketScenario("2025-01-14", [], unshifted_hazard_policies={"ACME-HZD": "thawed"})


def test_lvar_bangia_from_return_var() -> None:
    from finstack_quant.models.liquidity import lvar_bangia_from_return_var

    # 1% return VaR on USD 2m is USD -20,000; half a 0.6% spread on USD 2m is USD 6,000.
    result = lvar_bangia_from_return_var(var_return=-0.01, position_value=2_000_000, stressed_spread=0.006)
    assert (result.var, result.spread_cost, result.lvar) == (-20_000.0, 6_000.0, -26_000.0)
    with pytest.raises(ValueError, match="var_return"):
        lvar_bangia_from_return_var(0.01, 1.0, 0.0)
