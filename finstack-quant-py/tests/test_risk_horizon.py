"""Independent scenario return controls shared with the public WASM facade."""

import datetime
from decimal import Decimal
import json
from pathlib import Path

import pytest

from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.scenarios import (
    HorizonBreakeven,
    HorizonResult,
    OperationSpec,
    RateBindingSpec,
    ScenarioSpec,
    apply_scenario,
    build_template_component,
    compose_scenarios,
    compute_horizon_return,
    horizon_breakeven,
    normalize_horizon_return,
)
from finstack_quant.statements import FinancialModelSpec, ModelBuilder
from finstack_quant.valuations.instruments import Bond

_PARALLEL_HORIZON = {
    "method": "parallel",
    "execution_policy": "parallel",
    "full_cross_attribution": False,
    "residual_abs": 1,
    "residual_fraction": 0.001,
}


def test_deposit_annualization_on_binary_discount_knots() -> None:
    # Reuse the original inputs only. No output from the parity archive is a reference.
    source = json.loads((Path(__file__).parent / "data/scenarios_wasm_parity.json").read_bytes())["horizon"]
    market = MarketContext.from_json(json.dumps(source["market"]))
    scenario = ScenarioSpec.from_json(json.dumps(source["scenario"]))
    report = compute_horizon_return(
        source["instrument"],
        market,
        source["as_of"],
        scenario,
        controls=_PARALLEL_HORIZON,
    )
    for result in (report, HorizonResult.from_json(report.to_json())):
        assert result.horizon_days == 31
        # Single rate action on a still-live deposit. No cash is due, no
        # cross-effect remains, and reporting translation is inactive.
        assert result.settlement_cash == {"currency": "USD", "amount": "0"}
        assert result.controls["method"] == "parallel"
        assert result.controls["execution_policy"] == "parallel"
        summary = json.loads(result.to_json())["summary"]
        assert summary["cross_factor_contribution"] == 0.0
        assert summary["residual_contribution"] == 0.0
        assert summary["fx_translation_active"] is False
        assert summary["fx_translation_contribution"] is None
        assert abs(result.initial_value - 999876.5946955216) < 1e-8
        assert abs(result.terminal_value - 1002266.2667288688) < 1e-8
        assert abs(result.attribution.total_pnl - 2389.6720333471567) < 1e-8
        assert result.total_return is not None
        assert abs(result.total_return - 0.00238996696794853) < 1e-12
        assert result.annualized_return is not None
        assert abs(result.annualized_return - 0.028505070795279728) < 1e-12
        carry = result.factor_contribution("carry")
        rates = result.factor_contribution("rates_curves")
        assert carry is not None
        assert rates is not None
        assert abs(carry - 0.0034203488888842706) < 1e-12
        assert abs(rates + 0.0010303819209357408) < 1e-12
    elected = compute_horizon_return(
        source["instrument"],
        market,
        source["as_of"],
        scenario,
        controls={**_PARALLEL_HORIZON, "model": "discounting"},
    )
    assert abs(elected.terminal_value - 1002266.2667288688) < 1e-8
    wire = json.loads(elected.to_json())
    assert wire["controls"]["model"] == "discounting"
    assert wire["attribution"]["meta"]["opening_provenance"]["model"] == "discounting"
    assert wire["attribution"]["meta"]["closing_provenance"]["model"] == "discounting"
    wire["controls"]["model"] = "black76"
    with pytest.raises(ValueError, match="inconsistent horizon pricing provenance"):
        HorizonResult.from_json(json.dumps(wire))
    # Mutate a single field of a priced result. The other checks remain valid.
    wire = json.loads(report.to_json())
    wire["initial_value"]["amount"] = "invalid"
    with pytest.raises(ValueError, match="invalid HorizonResult JSON"):
        HorizonResult.from_json(json.dumps(wire))
    wire = json.loads(report.to_json())
    wire["attribution"]["rates_curves_pnl"]["currency"] = "EUR"
    with pytest.raises(ValueError, match="Currency mismatch"):
        HorizonResult.from_json(json.dumps(wire))
    wire = json.loads(report.to_json())
    wire["terminal_value"]["amount"] = "99"
    with pytest.raises(ValueError, match="holder marks and cash do not reconcile"):
        HorizonResult.from_json(json.dumps(wire))


@pytest.mark.parametrize(
    ("pnl", "terminal", "days", "end", "total", "annual", "limit"),
    [
        # At 252 ACT/365F years the 20% and 2% moves probe the same log1p inputs
        # as cash A and B. Horizon growth permits one step of evaluation error.
        ("20", "120", 91980, "2276-11-15", 0.2, 0.0007237600292289698, 1.1e-19),
        ("2", "102", 91980, "2276-11-15", 0.02, 7.858494198471287e-05, 1.4e-20),
        ("0.0000000000000001", "100.0000000000000001", 365, "2026-01-15", 1e-18, 1e-18, 0.0),
        ("-0.0000000000000001", "99.9999999999999999", 365, "2026-01-15", -1e-18, -1e-18, 0.0),
        ("-100", "0", 365, "2026-01-15", -1.0, -1.0, 0.0),
        ("-120", "-20", 365, "2026-01-15", -1.2, None, 0.0),
        ("0", "100", 0, "2025-01-15", 0.0, None, 0.0),
    ],
)
def test_horizon_growth(
    pnl: str, terminal: str, days: int, end: str, total: float, annual: float | None, limit: float
) -> None:
    # Terminal wealth and civil days describe each independent reference.
    # Only the two Money amounts and calendar endpoints enter normalization.
    result = normalize_horizon_return(Money(100, "USD"), Money.from_decimal(Decimal(pnl), "USD"), "2025-01-15", end)
    assert result["total_return"] == total, f"USD {terminal} after {days} days"
    value = result["annualized_return"]
    if annual is None:
        assert value is None
    else:
        assert value is not None
        assert abs(value - annual) <= limit


def test_horizon_positive_decimal_balance_and_validation() -> None:
    # One cent remains. The holding ratio rounds to -1. A 365-day annual
    # projection would also display a false wipeout, which must raise.
    opening = Money.from_decimal(Decimal("10000000000000000"), "USD")
    loss = Money.from_decimal(Decimal("-9999999999999999.99"), "USD")
    holding = normalize_horizon_return(opening, loss, "2025-01-15", "2025-01-15")
    assert holding["total_return"] == -1.0
    assert holding["annualized_return"] is None
    with pytest.raises(RuntimeError, match="annualized horizon return collapsed positive growth"):
        normalize_horizon_return(opening, loss, "2025-01-15", "2026-01-15")
    # USD 0.01 / USD 1e16 gives 1e-18 positive growth over 7,300 days.
    long = normalize_horizon_return(opening, loss, "2025-01-15", "2045-01-10")
    assert long["total_return"] == -1.0
    assert long["annualized_return"] is not None
    assert abs(long["annualized_return"] + 0.8741074588205833) < 1e-12


def _projection_inputs(knots: list[tuple[float, float]], tenor: str | None) -> tuple[MarketContext, FinancialModelSpec]:
    market = MarketContext()
    market.insert(
        ForwardCurve(
            "FWD",
            "2025-01-01",
            knots,
            interp="log_linear",
            extrapolation="extend",
            day_count="act_365f",
            index_tenor=tenor,
        )
    )
    builder = ModelBuilder("projection")
    builder.periods("2025Q1..Q2", "2025Q1")
    builder.value("rate", [("2025Q1", 100.0), ("2025Q2", 200.0)])
    return market, builder.build()


def _project(knots: list[tuple[float, float]], tenor: str | None, operations: list[OperationSpec]) -> dict:
    market, model = _projection_inputs(knots, tenor)
    spec = ScenarioSpec("forecast", operations)
    result = apply_scenario(
        spec, market, "2025-01-01", model, options={"statements": {"cutoff": "full_snapshot", "bindings": []}}
    )
    return json.loads(result.to_json())


@pytest.mark.parametrize(
    ("quote", "target"),
    [("simple", 0.07591691412383794), ("continuous", 0.0752054794520548), ("periodic(1)", 0.07810565668599985)],
)
def test_rate_binding_uses_resolved_dates_and_output_day_count(quote: str, target: float) -> None:
    # Independent 90-digit log-linear worksheet, Jan 1 to Apr 1 2026, ACT/360 quote.
    binding = RateBindingSpec(
        "rate",
        {"kind": "projection", "curve_id": "FWD", "index_id": "FWD"},
        "2026-01-01",
        "2026-04-01",
        quote,
        DayCount.ACT_360,
    )
    result = _project(
        [(0.0, 1.0), (1.0, 0.9559974818331), (5.0, 0.7046880897187134)],
        "3M",
        [OperationSpec.rate_binding(binding)],
    )
    assert result["report"]["warnings"] == []
    values = result["model"]["nodes"]["rate"]["values"]
    assert values["2025Q1"] == 100.0
    assert abs(values["2025Q2"] - target) < 1e-12
    statements = result["report"]["statements"]
    assert statements["actions"][0]["effects"][0]["before"] == 200.0
    assert abs(statements["actions"][0]["effects"][0]["after"] - target) < 1e-12
    assert abs(statements["result"]["cells"]["rate"]["2025Q2"]["value"] - target) < 1e-12


@pytest.mark.parametrize(
    ("bp", "target"),
    [(2.220446049250313e-12, 2.220446049250313e-16), (-2.220446049250313e-12, -2.220446049250313e-16)],
)
def test_tiny_projection_shock(bp: float, target: float) -> None:
    # Flat zero curve. Over the full ACT/365F year the continuous quote moves by ±2⁻⁵².
    result = _project(
        [(0.0, 1.0), (1.0, 1.0), (2.0, 1.0)],
        "1Y",
        [
            OperationSpec.curve_parallel_bp("forward", "FWD", bp),
            OperationSpec.rate_binding(
                RateBindingSpec(
                    "rate",
                    {"kind": "projection", "curve_id": "FWD", "index_id": "FWD"},
                    "2026-01-01",
                    "2027-01-01",
                    "continuous",
                    DayCount.ACT_365F,
                )
            ),
        ],
    )
    assert result["report"]["warnings"] == []
    values = result["model"]["nodes"]["rate"]["values"]
    assert values["2025Q1"] == 100.0
    assert abs(values["2025Q2"] - target) < 1e-30


def test_projection_without_tenor_needs_resolved_dates() -> None:
    market, model = _projection_inputs([(0.0, 1.0), (2.0, 1.0)], None)
    undated = (
        '{"id":"forecast","operations":[{"kind":"rate_binding","binding":'
        '{"node_id":"rate","curve_id":"FWD","tenor":"1Y","compounding":"simple"}}]}'
    )
    with pytest.raises(ValueError, match="unknown field"):
        apply_scenario(
            ScenarioSpec.from_json(undated),
            market,
            "2025-01-01",
            model,
            options={"statements": {"cutoff": "full_snapshot", "bindings": []}},
        )
    assert json.loads(model.to_json())["nodes"]["rate"]["values"] == {"2025Q1": 100.0, "2025Q2": 200.0}
    # SCENARIOS-012. Equal unit factors have exactly zero log growth over the dated interval.
    binding = RateBindingSpec(
        "rate",
        {"kind": "projection", "curve_id": "FWD", "index_id": "FWD"},
        "2026-01-01",
        "2026-04-01",
        "simple",
        DayCount.ACT_365F,
    )
    spec = ScenarioSpec("forecast", [OperationSpec.rate_binding(binding)])
    for omitted in ("start", "end"):
        invalid = json.loads(spec.to_json())
        del invalid["operations"][0]["binding"][omitted]
        with pytest.raises(ValueError, match=f"missing field `{omitted}`"):
            apply_scenario(
                ScenarioSpec.from_json(json.dumps(invalid)),
                market,
                "2025-01-01",
                model,
                options={"statements": {"cutoff": "full_snapshot", "bindings": []}},
            )
        assert json.loads(model.to_json())["nodes"]["rate"]["values"] == {"2025Q1": 100.0, "2025Q2": 200.0}
    result = apply_scenario(
        spec,
        market,
        "2025-01-01",
        model,
        options={"statements": {"cutoff": "full_snapshot", "bindings": []}},
    )
    wire = json.loads(result.to_json())
    assert wire["model"]["nodes"]["rate"]["values"] == {"2025Q1": 100.0, "2025Q2": 0.0}
    assert wire["report"]["warnings"] == []
    assert wire["report"]["statements"]["actions"][0]["effects"][0]["before"] == 200.0
    assert wire["report"]["statements"]["result"]["cells"]["rate"]["2025Q2"]["value"] == 0.0
    assert json.loads(model.to_json())["nodes"]["rate"]["values"] == {"2025Q1": 100.0, "2025Q2": 200.0}


def test_statement_exact_money_assignment_and_scale() -> None:
    # SCENARIOS-012. The Decimal change is exactly USD 1,000 and would be lost in binary64.
    builder = ModelBuilder("sales")
    builder.periods("2025Q1..Q1", None)
    builder.value("sales", [("2025Q1", Money(100, "USD"))])
    model = builder.build()
    market = MarketContext()
    spec = ScenarioSpec(
        "tiny",
        [
            OperationSpec.stmt_forecast_assign("sales", Money.from_decimal(Decimal("100000000000000000000"), "USD")),
            OperationSpec.stmt_forecast_percent("sales", 1e-15),
        ],
    )
    assignment = spec.to_operations_table().to_records()[0]
    assert assignment["amount"] == "100000000000000000000"
    assert assignment["currency"] == "USD"
    assert assignment["value"] is None
    with pytest.raises(ValueError, match="explicit observation cutoff"):
        apply_scenario(spec, market, "2025-01-01", model)
    result = apply_scenario(
        spec, market, "2025-01-01", model, options={"statements": {"cutoff": "full_snapshot", "bindings": []}}
    )
    expected = {"amount": "100000000000000001000", "currency": "USD"}
    assert json.loads(result.to_json())["model"]["nodes"]["sales"]["values"]["2025Q1"] == expected
    statements = result.report.statements
    assert statements is not None
    assert statements["actions"][0]["effects"][0]["before"] == {"amount": "100", "currency": "USD"}
    assert statements["actions"][1]["effects"][0]["after"] == expected
    assert statements["result"]["cells"]["sales"]["2025Q1"]["value"] == expected


def test_horizon_breakeven_keeps_equity_block_under_a_distinct_id() -> None:
    source = json.loads((Path(__file__).parent / "data/scenarios_wasm_parity.json").read_bytes())["horizon"]
    market = MarketContext.from_json(json.dumps(source["market"]))
    market.insert_equity_quote("SPX", 100, "USD")
    market.insert_equity_quote("RTY", 80, "USD")
    equity = build_template_component("gfc_2008", "gfc_2008_equity")
    shift = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 1000.0)
    with pytest.raises(ValueError, match="compose_scenarios with a distinct scenario ID"):
        horizon_breakeven(source["instrument"], market, source["as_of"], equity, shift, controls=_PARALLEL_HORIZON)
    trial = compose_scenarios("deposit-gfc-rate-root", [equity])
    solved = horizon_breakeven(source["instrument"], market, source["as_of"], trial, shift, controls=_PARALLEL_HORIZON)
    # This deposit has no equity exposure. Same-day P&L is exactly zero at the left endpoint.
    for result in (solved, HorizonBreakeven.from_json(solved.to_json())):
        assert result.shift_bp == 0.0
        assert result.result.attribution.total_pnl == 0.0
        report = result.result.scenario_report
        assert report.scenario_id == "deposit-gfc-rate-root"
        assert report.template_lineage[0]["components"] == ["gfc_2008_equity"]


def test_horizon_breakeven_tabular_exports() -> None:
    as_of = datetime.date(2025, 1, 15)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    bond = Bond.fixed("NOTE", Money(1_000_000, "USD"), 0.05, as_of, datetime.date(2030, 1, 15), "none", "USD-OIS")
    hold = ScenarioSpec(
        "hold",
        [
            OperationSpec.time_roll_forward(
                "3M",
                True,
                "weekends_only_modified_following",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            )
        ],
    )
    rise = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0)
    breakeven = horizon_breakeven(
        bond,
        market,
        as_of,
        hold,
        rise,
        controls=_PARALLEL_HORIZON,
    )

    # The NOTE reference in test_notebook_library_calls_b2.py independently solves
    # for the shift equating the USD 1,042,961.98103159624 opening PV and day-90 PV.
    assert breakeven.shift_bp == pytest.approx(23.193614962108767, rel=0.0, abs=1e-6)
    edited = json.loads(breakeven.to_json())
    edited["shift_bp"] = 999.0
    with pytest.raises(ValueError, match="final direct parallel curve action"):
        HorizonBreakeven.from_json(json.dumps(edited))

    arrow = breakeven.to_arrow()
    frame = breakeven.to_pandas()
    expected_cols = ["shift_bp", *breakeven.result.to_pandas().columns.tolist()]
    assert list(frame.columns) == expected_cols
    assert len(frame) == 1
    assert frame["shift_bp"].iloc[0] == pytest.approx(breakeven.shift_bp, rel=0.0, abs=0.0)
    assert frame["shift_bp"].iloc[0] == pytest.approx(23.193614962108767, rel=0.0, abs=1e-6)
    assert arrow.to_pandas()["shift_bp"].iloc[0] == pytest.approx(23.193614962108767, rel=0.0, abs=1e-6)
    assert arrow.to_pandas().columns.tolist() == expected_cols
