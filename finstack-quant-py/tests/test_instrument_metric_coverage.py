"""Direct pricing requests for the 47 gaps identified in the instrument chart audit."""

from __future__ import annotations

import json
import math
from pathlib import Path

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult, calculate_var
from finstack_quant.valuations.instruments import AssetBackedFacility, AssetPool, Bond, MarketHistory, price_instrument

ROOT = Path(__file__).resolve().parents[2]
INVENTORY = ROOT / "finstack-quant/valuations/tests/instruments/pricing-cases.json"
CASES = {row["type"]: row for row in json.loads(INVENTORY.read_text())["cases"]}


def _source(kind: str, field: str) -> dict:
    """Load the reference pricing input, including its registry patches."""
    case = CASES[kind]
    source = case[field + "Source"]
    value = json.loads((ROOT / source["path"]).read_text())
    for key in source["pointer"]:
        value = value[key]
    for patch in case[field + "Patches"]:
        node = value
        *parents, key = patch["path"]
        for parent in parents:
            node = node[parent]
        node[key] = patch["value"]
    return value


def _inputs(kind: str) -> tuple[dict, MarketContext, str, str]:
    request = CASES[kind]["request"]
    market = MarketContext.from_json(json.dumps(_source(kind, "market")))
    return _source(kind, "instrument"), market, request["asOf"], request["model"]


@pytest.mark.parametrize("kind", ["agency_tba", "bond_future", "composite"])
@pytest.mark.parametrize("metric", ["carry_total", "coupon_income", "funding_cost", "pull_to_par", "roll_down"])
def test_direct_carry(kind: str, metric: str) -> None:
    result = price_instrument(*_inputs(kind), [metric])
    assert math.isfinite(result[metric])


@pytest.mark.parametrize("kind", ["agency_tba", "cap_floor", "cds_option", "composite"])
@pytest.mark.parametrize("metric", ["theta_carry", "theta_roll_down"])
def test_direct_theta_components(kind: str, metric: str) -> None:
    result = price_instrument(*_inputs(kind), [metric])
    assert math.isfinite(result[metric])


@pytest.mark.parametrize(("kind", "days"), [("agency_tba", 1.0), ("cds_option", 365.0 / 365.25), ("composite", 1.0)])
def test_direct_theta_horizon(kind: str, days: float) -> None:
    """The CDS option shortens ACT/365F exercise time by 1/365.25 year."""
    result = price_instrument(*_inputs(kind), ["theta_period_days"])
    assert result["theta_period_days"] == pytest.approx(days)


@pytest.mark.parametrize(
    ("kind", "metric"), [("agency_tba", "theta"), ("range_accrual", "vanna"), ("range_accrual", "volga")]
)
def test_direct_greeks(kind: str, metric: str) -> None:
    result = price_instrument(*_inputs(kind), [metric])
    assert math.isfinite(result[metric])


@pytest.mark.parametrize("metric", ["hvar", "expected_shortfall"])
def test_composite_tail_risk_uses_joint_history(metric: str) -> None:
    book, market, day, model = _inputs("composite")
    # Expose the two fixed reference marks to historical shocks at unchanged base prices.
    for leg in book["instrument"]["spec"]["spec"]["legs"]:
        spec = leg["instrument"]["spec"]
        market.insert_price(spec["ticker"], spec["quoted_spot"], spec["currency"])
        spec.update(spot_id=spec["ticker"], quoted_spot=None)
    shocks = [("2024-12-27", -0.10, -0.19), ("2024-12-30", 0.10, 0.18), ("2024-12-31", -0.05, -0.07)]
    scenarios = [
        {
            "date": when,
            "shifts": [
                {"factor": {"type": "equity_spot", "ticker": ticker}, "shift": shift}
                for ticker, shift in (("LONG", long_move), ("SHORT", short_move))
            ],
        }
        for when, long_move, short_move in shocks
    ]
    history = MarketHistory(day, len(scenarios), scenarios)
    joint = calculate_var([book], market, history, day, model=model)
    assert joint.pnl_distribution == pytest.approx([-6.2, 1.3, 7.1])
    result = price_instrument(book, market, day, model, [metric], {"market_history": history})
    assert math.isfinite(result[metric])
    assert result[metric] == pytest.approx(joint.var if metric == "hvar" else joint.expected_shortfall)


@pytest.mark.parametrize("metric", ["hazard01", "bucketed_hazard01"])
def test_facility_hazard_risk_uses_collateral_curve(metric: str) -> None:
    facility = AssetBackedFacility.from_json(json.dumps(_source("asset_backed_facility", "instrument")))
    day = facility.closing_date
    usd = Currency("USD")
    # Replace the assumed-default pool with one borrower whose bond uses the hazard curve.
    bond = Bond.fixed("Borrower", Money(100_000_000, usd), 0.07, day, "2029-01-15", "none", "USD-OIS")
    borrower = bond.to_builder().credit_curve_id("BORROWER-HZ").build()
    pool = AssetPool("Pool", "clo", usd).with_instruments(bonds=[borrower])
    facility = facility.to_builder().collateral(pool).build()
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
    nodes = [(1.0, 0.10), (3.0, 0.15), (5.0, 0.20)]
    market.insert(HazardCurve("BORROWER-HZ", day, nodes, recovery_rate=0.4, day_count="act_365f"))
    result = price_instrument(facility, market, day, metrics=[metric])
    assert math.isfinite(result[metric])
    assert result[metric] != 0
    assert any(key.startswith(f"{metric}::BORROWER-HZ") for key in result.metrics)


def _breakeven(args: tuple[dict, MarketContext, str, str], target: str) -> ValuationResult:
    # Request only the output. The registry must supply both dependencies.
    config = {"target": target, "mode": "linear"}
    return price_instrument(*args, ["breakeven"], {"metric_pricing_overrides": {"breakeven_config": config}})


@pytest.mark.parametrize(
    ("kind", "target", "sensitivity", "unit", "risk_sign"),
    [
        ("agency_tba", "ytm", "dv01", "basis_points", -1),
        ("bond_future", "ytm", "dv01", "basis_points", -1),
        ("equity", "price", "delta", "price_points", 1),
        ("commodity_future", "price", "delta", "price_points", 1),
        ("equity_total_return_future", "price", "delta", "price_points", 1),
        ("fx_future", "fx", "fx01", "percent", 1),
        ("fx_spot", "fx", "fx01", "percent", 1),
        ("ndf", "fx", "fx01", "percent", 1),
        ("volatility_index_future", "vol_index", "delta_vol", "index_points", 1),
        ("discounted_cash_flow", "wacc", "dcf::wacc01", "basis_points", -1),
        ("real_estate_asset", "discount_rate", "real_estate::discount_rate01", "basis_points", -1),
        ("private_markets_fund", "nav", "nav01", "percent", 1),
        ("basket", "basket_mark", "basket_mark_shock", "percent", 1),
    ],
)
def test_linear_breakeven_offsets_carry_in_target_units(
    kind: str, target: str, sensitivity: str, unit: str, risk_sign: int
) -> None:
    args = _inputs(kind)
    direct = _breakeven(args, target)
    components = price_instrument(*args, ["carry_total", sensitivity])
    exposure = components[sensitivity]
    carry = components["carry_total"]
    assert exposure * risk_sign > 0
    assert direct["breakeven"] * exposure == pytest.approx(-carry, abs=1e-10, rel=1e-12)
    if carry == 0:
        assert direct["breakeven"] == 0
    assert direct.metric_units()["breakeven"] == unit
    assert ValuationResult.from_json(direct.to_json()).metric_units()["breakeven"] == unit


def test_composite_breakeven_uses_net_carry_and_net_dv01() -> None:
    """A 3-long, 1-short position has twice the carry and DV01 of one bond."""
    args = _inputs("composite")
    composite, market, as_of, model = args
    spec = composite["instrument"]["spec"]
    legs = spec["spec"]["legs"]
    resolved = spec["state"]["resolved_legs"]
    # Both equity legs in the inventory have zero DV01. Use two Treasury
    # holdings with the same yield basis and keep the reference identifiers.
    for leg, state, quantity in zip(legs, resolved, (3.0, -1.0), strict=True):
        bond = _source("bond", "instrument")["instrument"]
        bond["spec"]["id"] = leg["instrument_id"]
        leg["instrument"] = bond
        leg["score"] = state["quantity"] = quantity
    direct = _breakeven(args, "ytm")
    metrics = ["carry_total", "dv01"]
    net = price_instrument(*args, metrics)
    single = price_instrument(_source("bond", "instrument"), market, as_of, model, metrics)
    for key in metrics:
        assert net[key] == pytest.approx(2 * single[key])
    assert direct["breakeven"] > 0
    assert direct["breakeven"] * net["dv01"] == pytest.approx(-net["carry_total"])
    assert direct.metric_units()["breakeven"] == "basis_points"


def test_off_market_ndf_uses_one_percent_relative_fx_move() -> None:
    """Move the strike off the quoted forward so the signed shift is observable."""
    args = _inputs("ndf")
    spec = args[0]["instrument"]["spec"]
    spec["contract_rate"] = CASES["ndf"]["edit"]["to"]
    components = price_instrument(*args, ["carry_total", "fx01"])
    assert components["carry_total"] < 0
    direct = _breakeven(args, "fx")
    # The contract quotes CNY per USD. FX01 measures USD per CNY.
    assert spec["quote_convention"] == "base_per_settlement"
    quote = spec["quoted_forward"]
    spec["quoted_forward"] = quote / 1.01
    up = price_instrument(*args).price
    spec["quoted_forward"] = quote / 0.99
    down = price_instrument(*args).price
    per_percent = (up - down) / 2
    assert components["fx01"] == pytest.approx(per_percent)
    assert direct["breakeven"] == pytest.approx(-components["carry_total"] / per_percent)


def test_fixed_vol_index_price_rejects_zero_sensitivity_even_at_zero_carry() -> None:
    args = _inputs("volatility_index_future")
    terms = args[0]["instrument"]["spec"]["terms"]
    terms["quoted_price"] = terms["entry_price"]
    components = price_instrument(*args, ["carry_total", "delta_vol"])
    assert components["carry_total"] == components["delta_vol"] == 0
    with pytest.raises(ValueError, match="delta_vol"):
        _breakeven(args, "vol_index")


def test_unavailable_sensitivity_names_the_missing_risk() -> None:
    with pytest.raises(ValueError, match="requires delta"):
        _breakeven(_inputs("fx_spot"), "price")
