"""Direct pricing requests for the 47 gaps identified in the instrument chart audit."""

from __future__ import annotations

import json
import math

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult, calculate_var
from finstack_quant.valuations.instruments import AssetBackedFacility, AssetPool, MarketHistory, price_instrument
from tests._bond_factory import make_fixed_bond
from tests.tests_typed_helpers import CASES, pricing_inputs, pricing_source


@pytest.mark.parametrize("kind", ["agency_tba", "bond_future", "composite"])
@pytest.mark.parametrize("metric", ["carry_total", "coupon_income", "funding_cost"])
def test_direct_carry(kind: str, metric: str) -> None:
    result = price_instrument(*pricing_inputs(kind), [metric])
    assert math.isfinite(result[metric])


@pytest.mark.parametrize("kind", ["agency_tba", "bond_future"])
@pytest.mark.parametrize("metric", ["pull_to_par", "roll_down"])
def test_direct_carry_partitions(kind: str, metric: str) -> None:
    result = price_instrument(*pricing_inputs(kind), [metric])
    assert math.isfinite(result[metric])


@pytest.mark.parametrize("metric", ["pull_to_par", "roll_down"])
def test_composite_equity_legs_omit_carry_partitions(metric: str) -> None:
    with pytest.raises(KeyError, match=metric):
        price_instrument(*pricing_inputs("composite"), [metric])


@pytest.mark.parametrize("kind", ["agency_tba", "cap_floor", "cds_option", "composite"])
@pytest.mark.parametrize("metric", ["theta_carry", "theta_roll_down"])
def test_direct_theta_components(kind: str, metric: str) -> None:
    result = price_instrument(*pricing_inputs(kind), [metric])
    assert math.isfinite(result[metric])


@pytest.mark.parametrize("kind", ["agency_tba", "cds_option", "composite"])
def test_direct_theta_horizon(kind: str) -> None:
    """Daily theta includes a full day even for the CDS option's fixed-market diffusion step."""
    result = price_instrument(*pricing_inputs(kind), ["theta_period_days"])
    assert result["theta_period_days"] == 1.0


@pytest.mark.parametrize(
    ("kind", "metric"), [("agency_tba", "theta"), ("range_accrual", "vanna"), ("range_accrual", "volga")]
)
def test_direct_greeks(kind: str, metric: str) -> None:
    result = price_instrument(*pricing_inputs(kind), [metric])
    assert math.isfinite(result[metric])


# Linear 5th-percentile interpolation (-5.45) and lowest-5%-mass tail mean (-6.2) for [-6.2, 1.3, 7.1].
@pytest.mark.parametrize(("metric", "expected"), [("hvar", -5.45), ("expected_shortfall", -6.2)])
def test_composite_tail_risk_uses_joint_history(metric: str, expected: float) -> None:
    book, market, day, model = pricing_inputs("composite")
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
    history = MarketHistory(day, scenarios)
    var_config = {"confidence_level": 0.95, "method": "full_revaluation"}
    joint = calculate_var([book], market, history, day, var_config, model=model)
    assert joint.pnl_distribution == pytest.approx([-6.2, 1.3, 7.1])
    result = price_instrument(
        book,
        market,
        day,
        model,
        [metric],
        {"market_history": history, "metric_pricing_overrides": {"var_config": var_config}},
    )
    assert joint.var == pytest.approx(-5.45)
    assert joint.expected_shortfall == pytest.approx(-6.2)
    assert result[metric] == pytest.approx(expected)


@pytest.mark.parametrize("metric", ["hazard01", "bucketed_hazard01"])
def test_facility_hazard_risk_uses_collateral_curve(metric: str) -> None:
    facility = AssetBackedFacility.from_json(json.dumps(pricing_source("asset_backed_facility", "instrument")))
    day = facility.closing_date
    usd = Currency("USD")
    # Replace the assumed-default pool with one borrower whose bond uses the hazard curve.
    bond = make_fixed_bond("Borrower", Money(100_000_000, usd), 0.07, day, "2029-01-15", "none", "USD-OIS")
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
    ("kind", "target", "sensitivity", "unit", "risk", "carry", "breakeven"),
    [
        # Offline 60-digit Decimal 100 PSA pool, 4.5% WAC, 25th-day USNY following
        # remittance, settlement month as PSA month 1. Parallel 1bp shocks apply
        # Rec 14 survival-exponent SMM response (1 - (1 - smm)^exp(-beta * dr)).
        ("agency_tba", "ytm", "dv01", "basis_points", -6848.271187382691, 74.462774231379, 0.0108732221890643),
        # QuantLib US Government Bond dates, forward at 22 Sep 2025, cheapest of the example's two
        # notes: the 3-7/8s of August 2033 at a conversion factor of 0.8698
        # (.plans/notebook-analyst-remediation/o4-references/bond_future_catalogue_case.py).
        ("bond_future", "ytm", "dv01", "basis_points", -842.0758055618904, 0, 0),
        # Contract sizes and relative quote shocks, in the reported units.
        ("equity", "price", "delta", "price_points", 100, 0, 0),
        # 1450-day ACT/360, 15bp spread, 5300 reference spot.
        (
            "equity_total_return_future",
            "price",
            "delta",
            "price_points",
            1006.041666666667,
            -22.083333333333,
            0.02195071443363015,
        ),
        ("fx_spot", "fx", "fx01", "percent", 11000, 0, 0),
        ("ndf", "fx", "fx01", "percent", 13293.554559128323, 0, 0),
        ("volatility_index_future", "vol_index", "delta_vol", "index_points", 4651.162790697675, 0, 0),
        # Offline ACT/365.25 mid-period FCFF, 10% WACC and 2% perpetual growth.
        ("discounted_cash_flow", "wacc", "dcf::wacc01", "basis_points", -113801.54320966452, 0, 0),
        # Annual USD 100k, 5.5% exit cap, 8% ACT/365F discounting.
        (
            "real_estate_asset",
            "discount_rate",
            "real_estate::discount_rate01",
            "basis_points",
            -678.3308372290339,
            345.07576528955974,
            0.5087130738434,
        ),
        # NAV-mark mode (Decision #22): explicit USD 10m unrealized_nav with the two
        # future contributions on the 1Y 0.97 log-linear curve (1% NAV01 = USD 100,000).
        (
            "private_markets_fund",
            "nav",
            "nav01",
            "percent",
            100_000.0,
            -581.1961511140689,
            0.005811961511140689,
        ),
        ("basket", "basket_mark", "basket_mark_shock", "percent", 1472000, 0, 0),
    ],
)
def test_linear_breakeven_offsets_carry_in_target_units(
    kind: str, target: str, sensitivity: str, unit: str, risk: float, carry: float, breakeven: float
) -> None:
    args = pricing_inputs(kind)
    if kind == "private_markets_fund":
        inst, mkt, day, model = args
        with pytest.raises(ValueError, match="unrealized_nav"):
            price_instrument(inst, mkt, day, model, ["nav01"])
        spec = inst["instrument"]["spec"]
        spec["events"] = [e for e in spec["events"] if e["kind"] == "contribution"]
        spec["unrealized_nav"] = {"amount": "10000000", "currency": "USD"}
        args = (inst, mkt, day, model)
    direct = _breakeven(args, target)
    components = price_instrument(*args, ["carry_total", sensitivity])
    assert components[sensitivity] == pytest.approx(risk, abs=2e-8)
    assert components["carry_total"] == pytest.approx(carry, abs=1e-9)
    assert direct["breakeven"] == pytest.approx(breakeven, abs=1e-12)
    assert direct.metric_units()["breakeven"] == unit
    assert ValuationResult.from_json(direct.to_json()).metric_units()["breakeven"] == unit


def test_composite_breakeven_uses_net_carry_and_net_dv01() -> None:
    """A 3-long, 1-short position has twice the carry and DV01 of one bond."""
    args = pricing_inputs("composite")
    composite, market, as_of, model = args
    spec = composite["instrument"]["spec"]
    legs = spec["spec"]["legs"]
    resolved = spec["state"]["resolved_legs"]
    # Both equity legs in the inventory have zero DV01. Use two Treasury
    # holdings with the same yield basis and keep the reference identifiers.
    for leg, state, quantity in zip(legs, resolved, (3.0, -1.0), strict=True):
        bond = pricing_source("bond", "instrument")["instrument"]
        bond["spec"]["id"] = leg["instrument_id"]
        leg["instrument"] = bond
        leg["score"] = state["quantity"] = quantity
    direct = _breakeven(args, "ytm")
    metrics = ["carry_total", "dv01"]
    net = price_instrument(*args, metrics)
    single = price_instrument(pricing_source("bond", "instrument"), market, as_of, model, metrics)
    # QuantLib US Government Bond dates, 4.25% semiannual, USD 1m.
    # Log-linear 1Y 0.97 / 40Y 0.30 factors rebased on 1 Jan 2025, centered 1bp shock.
    assert single["carry_total"] == pytest.approx(91.92447908968938, abs=1e-9)
    assert single["dv01"] == pytest.approx(-841.6987616495462, abs=1e-8)
    assert net["carry_total"] == pytest.approx(183.84895817937877, abs=1e-9)
    assert net["dv01"] == pytest.approx(-1683.3975232990924, abs=1e-8)
    assert direct["breakeven"] == pytest.approx(0.10921303829595452, abs=1e-12)
    assert direct.metric_units()["breakeven"] == "basis_points"


def test_off_market_ndf_uses_one_percent_relative_fx_move() -> None:
    """Move the strike off the quoted forward so the signed shift is observable."""
    args = pricing_inputs("ndf")
    spec = args[0]["instrument"]["spec"]
    spec["contract_rate"] = CASES["ndf"]["edit"]["to"]
    components = price_instrument(*args, ["carry_total", "fx01"])
    direct = _breakeven(args, "fx")
    # Offline CNY 10m settlement on 15 Mar 2025, 7.25 forward against
    # 7.20 strike. The 1% shock is in USD per CNY and carry is one day.
    assert spec["quote_convention"] == "base_per_settlement"
    assert components["fx01"] == pytest.approx(13_293.554559128323, abs=1e-8)
    assert components["carry_total"] == pytest.approx(-0.7704110195775264, abs=1e-9)
    assert direct["breakeven"] == pytest.approx(5.795372608212648e-05, abs=1e-14)


def test_fixed_vol_index_price_rejects_zero_sensitivity_even_at_zero_carry() -> None:
    args = pricing_inputs("volatility_index_future")
    terms = args[0]["instrument"]["spec"]["terms"]
    terms["quoted_price"] = terms["entry_price"]
    components = price_instrument(*args, ["carry_total", "delta_vol"])
    assert components["carry_total"] == components["delta_vol"] == 0
    with pytest.raises(ValueError, match="delta_vol"):
        _breakeven(args, "vol_index")


def test_unavailable_sensitivity_names_the_missing_risk() -> None:
    with pytest.raises(ValueError, match="Metric 'delta' is not applicable"):
        _breakeven(pricing_inputs("fx_spot"), "price")


@pytest.mark.parametrize(("kind", "target"), [("commodity_future", "price"), ("fx_future", "fx")])
def test_live_futures_reject_carry_and_linear_breakeven(kind: str, target: str) -> None:
    with pytest.raises(ValueError, match="complete contractual cashflow schedule is unavailable"):
        _breakeven(pricing_inputs(kind), target)
