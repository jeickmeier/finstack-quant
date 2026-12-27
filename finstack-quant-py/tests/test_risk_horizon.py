"""Independent scenario return controls shared with the public WASM facade."""

import datetime
import json
from pathlib import Path

import pytest

from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.scenarios import (
    HorizonResult,
    OperationSpec,
    RateBindingSpec,
    ScenarioSpec,
    apply_scenario,
    compute_horizon_return,
    horizon_breakeven,
)
from finstack_quant.statements import ModelBuilder
from finstack_quant.valuations.instruments import Bond

_HORIZON = Path(__file__).parents[2] / "finstack-quant/scenarios/schemas/scenarios/1/horizon_result.schema.json"


def test_deposit_annualization_on_binary_discount_knots() -> None:
    # Reuse the original inputs only. No output from the parity archive is a reference.
    source = json.loads((Path(__file__).parent / "data/scenarios_wasm_parity.json").read_bytes())["horizon"]
    market = MarketContext.from_json(json.dumps(source["market"]))
    scenario = ScenarioSpec.from_json(json.dumps(source["scenario"]))
    report = compute_horizon_return(source["instrument"], market, source["as_of"], scenario)
    for result in (report, HorizonResult.from_json(report.to_json())):
        assert result.horizon_days == 31
        assert abs(result.initial_value - 999876.5946955216) < 1e-8
        assert abs(result.terminal_value - 1002266.2667288688) < 1e-8
        assert abs(result.attribution.total_pnl - 2389.6720333471567) < 1e-8
        assert abs(result.total_return - 0.00238996696794853) < 1e-12
        assert result.annualized_return is not None
        assert abs(result.annualized_return - 0.028505070795279728) < 1e-12
        assert abs(result.factor_contribution("carry") - 0.0034203488888842706) < 1e-12
        assert abs(result.factor_contribution("rates_curves") + 0.0010303819209357408) < 1e-12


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
    result = _holding("100", pnl, terminal, days, end)
    assert result.total_return == total
    value = result.annualized_return
    if annual is None:
        assert value is None
    else:
        assert value is not None
        assert abs(value - annual) <= limit


def _holding(initial: str, pnl: str, terminal: str, days: int, end: str) -> HorizonResult:
    # Decode a bare result through Rust, retaining the schema's empty factor buckets.
    data = json.loads(_HORIZON.read_bytes())["examples"][0]
    data["initial_value"]["amount"] = initial
    data["terminal_value"]["amount"] = terminal
    data["horizon_days"] = days
    attribution = data["attribution"]
    attribution["meta"].update(t0="2025-01-15", t1=end)
    for key in ("total_pnl", "carry", "mark_to_market_pnl"):
        attribution[key]["amount"] = pnl
    return HorizonResult.from_json(json.dumps(data))


def test_horizon_positive_decimal_balance_and_validation() -> None:
    # One cent remains. Rounded binary total return alone would indicate a wipeout.
    short = _holding("10000000000000000", "-9999999999999999.99", "0.01", 365, "2026-01-15")
    long = _holding("10000000000000000", "-9999999999999999.99", "0.01", 7300, "2045-01-10")
    assert short.total_return == -1.0
    assert short.annualized_return is None
    assert long.total_return == -1.0
    assert long.annualized_return is not None
    assert abs(long.annualized_return + 0.8741074588205833) < 1e-12
    with pytest.raises(ValueError, match="invalid HorizonResult JSON"):
        _holding("invalid", "0", "100", 365, "2026-01-15")


def _project(knots: list[tuple[float, float]], tenor: str | None, operations: list[OperationSpec]) -> dict:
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
    spec = ScenarioSpec("forecast", operations)
    result = apply_scenario(spec, market, "2025-01-01", builder.build())
    return json.loads(result.to_json())


@pytest.mark.parametrize(
    ("quote", "target"),
    [("simple", 0.07591691412383794), ("continuous", 0.0752054794520548), ("periodic(1)", 0.07810565668599985)],
)
def test_rate_binding_uses_index_tenor_and_output_day_count(quote: str, target: float) -> None:
    # Independent 90-digit log-linear worksheet, Jan 1 to Apr 1 2026, ACT/360 quote.
    binding = RateBindingSpec("rate", "FWD", "1Y", quote, DayCount.ACT_360)
    result = _project(
        [(0.0, 1.0), (1.0, 0.9559974818331), (5.0, 0.7046880897187134)],
        "3M",
        [OperationSpec.rate_binding(binding)],
    )
    assert result["report"]["warnings"] == []
    values = result["model"]["nodes"]["rate"]["values"]
    assert values["2025Q1"] == 100.0
    assert abs(values["2025Q2"] - target) < 1e-12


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
            OperationSpec.rate_binding(RateBindingSpec("rate", "FWD", "1Y", "continuous")),
        ],
    )
    assert result["report"]["warnings"] == []
    values = result["model"]["nodes"]["rate"]["values"]
    assert values["2025Q1"] == 100.0
    assert abs(values["2025Q2"] - target) < 1e-30


def test_missing_index_tenor_leaves_the_forecast_unchanged() -> None:
    binding = RateBindingSpec("rate", "FWD", "1Y", "simple")
    result = _project([(0.0, 1.0), (2.0, 1.0)], None, [OperationSpec.rate_binding(binding)])
    assert result["model"]["nodes"]["rate"]["values"] == {"2025Q1": 100.0, "2025Q2": 200.0}
    (warning,) = result["report"]["warnings"]
    assert warning["kind"] == "rate_binding_failed"
    assert "requires index_tenor metadata" in warning["reason"]


def test_horizon_breakeven_tabular_exports() -> None:
    as_of = datetime.date(2025, 1, 15)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    bond = Bond.fixed("NOTE", Money(1_000_000, "USD"), 0.05, as_of, datetime.date(2030, 1, 15), "none", "USD-OIS")
    hold = ScenarioSpec("hold", [OperationSpec.time_roll_forward("3M")])
    rise = OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0)
    breakeven = horizon_breakeven(bond, market, as_of, hold, rise)

    arrow = breakeven.to_arrow()
    frame = breakeven.to_pandas()
    expected_cols = ["shift_bp", *breakeven.result.to_pandas().columns.tolist()]
    assert list(frame.columns) == expected_cols
    assert len(frame) == 1
    assert frame["shift_bp"].iloc[0] == pytest.approx(breakeven.shift_bp, rel=0.0, abs=0.0)
    assert arrow.to_pandas().columns.tolist() == expected_cols
