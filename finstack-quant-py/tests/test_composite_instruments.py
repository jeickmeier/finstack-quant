"""Behavioral parity tests for generic composite instruments."""

from __future__ import annotations

import datetime as dt
from functools import partial
import json
from pathlib import Path

import pytest

from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import FxMatrix, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.portfolio import (
    Portfolio,
    PortfolioError,
    PortfolioPrimitiveExposureReport,
    primitive_exposures,
)
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.composite import (
    CompositeInstrument,
    CompositeLegSpec,
    CompositeSpec,
    RebalanceRule,
    WeightingMethod,
    history,
    history_from_spec,
)
from finstack_quant.valuations.instruments import price_instrument


def equity_envelope(instrument_id: str, price: float) -> dict:
    """Return a canonical explicit-price equity envelope."""
    return {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "equity",
            "spec": {
                "id": instrument_id,
                "ticker": instrument_id,
                "currency": "USD",
                "quantity": 1.0,
                "quoted_spot": price,
                "spot_id": None,
                "div_yield_id": None,
                "discrete_dividends": [],
                "discount_curve_id": "USD",
                "attributes": {},
            },
        },
    }


def fixed_spec() -> CompositeSpec:
    """Build a USD long-short fixed-quantity specification."""
    return CompositeSpec(
        "A-B",
        Currency("USD"),
        Money(100.0, Currency("USD")),
        [
            CompositeLegSpec("A", equity_envelope("A", 100.0), 1.0),
            CompositeLegSpec("B", equity_envelope("B", 90.0), -1.0),
        ],
        WeightingMethod.fixed_quantity(),
        RebalanceRule.manual(),
    )


def test_typed_composite_prices_and_decomposes() -> None:
    """Typed generic pricing and primitive reporting use the same Rust model."""
    market = MarketContext()
    resolved_result = fixed_spec().initialize(market, dt.date(2025, 1, 1))
    resolved = resolved_result.instrument

    assert resolved.state.resolved_legs == {"A": 1.0, "B": -1.0}
    assert [trade["quantity_delta"] for trade in resolved_result.trades] == [
        1.0,
        -1.0,
    ]

    priced = price_instrument(resolved, market, "2025-01-02")
    assert priced.instrument_id == "A-B"
    assert priced.price == pytest.approx(10.0)
    assert priced.currency == "USD"

    exposure = json.loads(resolved.primitive_exposures(market, dt.date(2025, 1, 2)).to_json())
    assert [item["instrument_id"] for item in exposure["aggregates"]] == ["A", "B"]
    assert [item["net_quantity"] for item in exposure["aggregates"]] == [1.0, -1.0]
    assert [float(item["gross_value"]["amount"]) for item in exposure["aggregates"]] == [100.0, 90.0]


def test_composite_retains_signed_share_deltas_and_their_bases() -> None:
    """Reporting FX translates the mark while the two equity deltas remain in shares."""
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.2)])
    market = MarketContext().insert_fx(fx)
    market.insert_price("A-SPOT", 100.0, currency="EUR")
    market.insert_price("B-SPOT", 90.0, currency="USD")
    euro = equity_envelope("A", 100.0)
    euro["instrument"]["spec"].update(currency="EUR", discount_curve_id="EUR", quoted_spot=None, spot_id="A-SPOT")
    usd_eq = equity_envelope("B", 90.0)
    usd_eq["instrument"]["spec"].update(quoted_spot=None, spot_id="B-SPOT")
    spec = CompositeSpec(
        "2A-B",
        Currency("USD"),
        Money(100.0, "USD"),
        [CompositeLegSpec("A", euro, 2.0), CompositeLegSpec("B", usd_eq, -1.0)],
        WeightingMethod.fixed_quantity(),
        RebalanceRule.manual(),
    )
    resolved = spec.initialize(market, dt.date(2025, 1, 1)).instrument
    priced = price_instrument(resolved, market, "2025-01-02", metrics=["delta"])
    assert priced.price == pytest.approx(150.0)
    share_basis = {"aggregation": "factor_quantity", "shock": "none"}
    for result in (priced, ValuationResult.from_json(priced.to_json())):
        assert result.metrics == {"delta::A-SPOT": 2.0, "delta::B-SPOT": -1.0}
        assert result.details["data"]["metric_bases"] == {"delta::A-SPOT": share_basis, "delta::B-SPOT": share_basis}

    incomplete = json.loads(priced.to_json())
    del incomplete["details"]["data"]["metric_bases"]
    with pytest.raises(ValueError, match="metric_bases"):
        ValuationResult.from_json(json.dumps(incomplete))


def test_composite_round_trip_and_flat_execution() -> None:
    """Resolved envelopes retain immutable quantities and execution deltas."""
    resolved = fixed_spec().initialize(MarketContext(), dt.date(2025, 1, 1)).instrument
    restored = CompositeInstrument.from_json(resolved.to_json())
    assert restored.state.resolved_legs == resolved.state.resolved_legs
    assert restored.execution_trades() == [
        {"instrument_id": "A", "instrument_type": "equity", "quantity_delta": 1.0},
        {"instrument_id": "B", "instrument_type": "equity", "quantity_delta": -1.0},
    ]


def test_fixed_composite_history_reconciles_flat_market() -> None:
    """Flat explicit-price observations produce zero P&L and a flat index."""
    market = MarketContext()
    market_state = json.loads(market.to_json())
    observations = [
        {"date": "2025-01-01", "state": market_state},
        {"date": "2025-01-02", "state": market_state, "settled_cashflows": {"A": [], "B": []}},
        {"date": "2025-01-03", "state": market_state, "settled_cashflows": {"A": [], "B": []}},
    ]
    result = history_from_spec(fixed_spec(), observations)
    rows = json.loads(result.to_json())
    assert len(rows) == 3
    assert [row["return_index"] for row in rows] == [100.0, 100.0, 100.0]
    assert [float(row["pnl"]["amount"]) for row in rows] == [0.0, 0.0, 0.0]


@pytest.mark.parametrize("entry_point", ["exposures", "from_spec", "run"])
def test_composite_metric_requests_reject_noncanonical_keys(entry_point: str) -> None:
    market = MarketContext()
    spec = fixed_spec()
    resolved = spec.initialize(market, dt.date(2025, 1, 1)).instrument
    observations = [{"date": "2025-01-01", "state": json.loads(market.to_json())}]
    metrics = ["pv01::USD_x2dOIS"]
    calls = {
        "exposures": partial(resolved.primitive_exposures, market, dt.date(2025, 1, 1), metrics),
        "from_spec": partial(history_from_spec, spec, observations, metrics=metrics),
        "run": partial(history, resolved, observations, metrics=metrics),
    }
    with pytest.raises(ValueError, match="noncanonical"):
        calls[entry_point]()


def test_portfolio_primitive_exposures_net_composite_legs_against_direct_positions() -> None:
    """PORT-009: portfolio look-through nets a composite leg against a direct position."""
    market = MarketContext()
    resolved = fixed_spec().initialize(market, dt.date(2025, 1, 1)).instrument
    composite = json.loads(resolved.to_json())["instrument"]
    direct = equity_envelope("A", 100.0)["instrument"]
    book = Portfolio.from_json(
        json.dumps({
            "id": "PRIMITIVE",
            "as_of": "2025-01-01",
            "base_currency": "USD",
            "entities": {"FUND": {"id": "FUND"}},
            "positions": [
                {
                    "position_id": "P-COMPOSITE",
                    "entity_id": "FUND",
                    "instrument_id": "A-B",
                    "instrument_spec": composite,
                    "quantity": 2.0,
                    "unit": "units",
                },
                {
                    "position_id": "P-DIRECT",
                    "entity_id": "FUND",
                    "instrument_id": "A",
                    "instrument_spec": direct,
                    "quantity": -2.0,
                    "unit": "units",
                },
            ],
        })
    )

    report = primitive_exposures(book, market, [])

    assert isinstance(report, PortfolioPrimitiveExposureReport)
    assert (str(report.base_currency), report.path_count, report.aggregate_count) == ("USD", 3, 2)
    frame = report.to_pandas().set_index("instrument_id")
    assert frame.loc["A", "net_quantity"] == 0.0
    assert frame.loc["A", "gross_quantity"] == 4.0
    assert frame.loc["A", "gross_value"] == pytest.approx(400.0)
    assert frame.loc["B", "net_quantity"] == -2.0
    path_table = report.to_paths_table()
    assert all(nullable for _, _, nullable in path_table.schema())
    assert all(nullable for _, _, nullable in report.to_arrow().schema())
    paths = path_table.to_pandas()
    assert sorted(paths["position_id"].tolist()) == ["P-COMPOSITE", "P-COMPOSITE", "P-DIRECT"]
    restored = PortfolioPrimitiveExposureReport.from_json(report.to_json())
    assert restored.to_json() == report.to_json()

    wire = json.loads(report.to_json())
    assert report.paths == wire["paths"]
    assert report.aggregates == wire["aggregates"]
    assert primitive_exposures(book, market, [], config=FinstackConfig()).to_json() == report.to_json()
    assert primitive_exposures(book, market, [], FinstackConfig()).to_json() == report.to_json()

    with pytest.raises(PortfolioError, match="non-additive"):
        primitive_exposures(book, market, ["ytm"])


# --------------------------------------------------------------------------- calendar rules (VALA-008)


def _monthly_rule(end: str | None = None) -> RebalanceRule:
    return RebalanceRule.calendar("2024-01-02", "1M", "weekends_only", "following", end=end)


@pytest.mark.parametrize("end", [None, "2024-01-02", "2024-12-02", "2024-12-15"])
def test_calendar_rebalance_rule_accepts_open_and_partial_ends(end: str | None) -> None:
    rule = _monthly_rule(end)
    payload = json.loads(rule.to_json())
    assert payload.get("end") == end
    assert json.loads(RebalanceRule.from_json(rule.to_json()).to_json()) == payload


def test_calendar_rebalance_rule_rejects_end_before_start() -> None:
    with pytest.raises(ValueError, match="end precedes start"):
        _monthly_rule("2023-12-01")


def test_open_ended_calendar_rule_rebalances_on_cadence_in_history() -> None:
    spec = CompositeSpec(
        "A-B",
        Currency("USD"),
        Money(100.0, Currency("USD")),
        [
            CompositeLegSpec("A", equity_envelope("A", 100.0), 1.0),
            CompositeLegSpec("B", equity_envelope("B", 90.0), -1.0),
        ],
        WeightingMethod.notional_weighted(Money(100.0, Currency("USD"))),
        _monthly_rule(),
    )
    flat = json.loads(MarketContext().to_json())
    dates = ["2024-01-02", "2024-01-20", "2024-02-02", "2024-02-15"]
    result = history_from_spec(
        spec,
        [
            {"date": date, "state": flat, **({"settled_cashflows": {"A": [], "B": []}} if idx > 0 else {})}
            for idx, date in enumerate(dates)
        ],
    )
    rows = json.loads(result.to_json())
    rebalanced = [row["date"] for row in rows if row["next_state_effective_date"] is not None]
    assert rebalanced == ["2024-02-02"]


# --------------------------------------------------------------------------- recalibrated metrics (VALA-002)


def _hazard_market(base: dt.date) -> MarketContext:
    from pathlib import Path

    from finstack_quant.calibration import calibrate

    path = Path(__file__).parents[2] / "finstack-quant/calibration/examples/market_bootstrap/03_single_name_hazard.json"
    envelope = json.loads(path.read_text())
    envelope.pop("$schema", None)
    for step in envelope["plan"]["steps"]:
        step["base_date"] = base.isoformat()
        if step["kind"] == "hazard":
            step.update({"id": "CORP-HAZARD", "curve_id": "CORP-HAZARD", "entity": "CORP"})
    for quote in envelope["market_data"]:
        if quote["kind"] == "cds_quote":
            quote["entity"] = "CORP"
    return calibrate(envelope).market


def test_composite_entry_points_price_cs01_like_price_instrument() -> None:
    from finstack_quant.valuations.instruments import CreditDefaultSwap

    base = dt.date(2024, 6, 20)
    market = _hazard_market(base)
    cds = CreditDefaultSwap.example()
    cds_b = CreditDefaultSwap.from_json(cds.to_json().replace(f'"{cds.id}"', f'"{cds.id}-B"'))
    usd = Currency("USD")

    def legs() -> list[CompositeLegSpec]:
        return [CompositeLegSpec(cds.id, cds, 1.0), CompositeLegSpec(cds_b.id, cds_b, -0.5)]

    fixed = CompositeSpec(
        "COMP", usd, Money(1e6, usd), legs(), WeightingMethod.fixed_quantity(), RebalanceRule.manual()
    )
    composite = fixed.initialize(market, base).instrument
    # Independent USD/bp worksheet on the USD-OIS input curve. Bootstrap
    # 80/110/130 bp quotes at +/-1 bp and integrate daily ACT/360 default
    # accrual with four-point Gauss-Legendre and the US Fed calendar.
    priced = price_instrument(composite, market, base, metrics=["cs01"])
    assert priced.metrics["cs01"] == pytest.approx(2_035.311799079773, rel=1e-12)

    def check_exposures(report: dict) -> None:
        rows = report["aggregates"]
        assert [row["instrument_id"] for row in rows] == ["CDS-CORP-5Y", "CDS-CORP-5Y-B"]
        assert [row["net_measures"]["cs01"] for row in rows] == pytest.approx(
            [4_070.623598159546, -2_035.311799079773], rel=1e-12
        )

    check_exposures(json.loads(composite.primitive_exposures(market, base, metrics=["cs01"]).to_json()))

    observations = [{"date": base.isoformat(), "state": json.loads(market.to_json())}]
    for result in (
        history(composite, observations, metrics=["cs01"]),
        history_from_spec(fixed, observations, metrics=["cs01"]),
    ):
        rows = json.loads(result.to_json())
        assert len(rows) == 1
        check_exposures(rows[0]["exposures"])

    weighted = CompositeSpec(
        "COMP",
        usd,
        Money(1e6, usd),
        legs(),
        WeightingMethod.metric_weighted(metric="cs01", anchor_leg_id=cds.id, anchor_quantity=1.0, neutralize=False),
        RebalanceRule.manual(),
    )
    weighted_composite = weighted.initialize(market, base).instrument
    assert weighted_composite.rebalance(market, base).instrument.to_json()


def test_undefined_spread_rejects_initialization_and_rebalance() -> None:
    payload = json.loads(fixed_spec().to_json())
    fixture = (
        Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/composite_spread_quantity.json"
    )
    payload["weighting_method"] = json.loads(fixture.read_text())
    for leg in payload["legs"]:
        leg["instrument"]["spec"].update(spot_id=leg["instrument_id"], quoted_spot=None)
    spec = CompositeSpec.from_json(json.dumps(payload))

    def prices(a: float) -> MarketContext:
        return MarketContext().insert_price("A", a).insert_price("B", 100.0)

    day = dt.date(2025, 1, 2)
    with pytest.raises(RuntimeError, match="by zero"):
        spec.initialize(prices(100.0), day)
    for price, sign in [(101.0, 1.0), (99.0, -1.0)]:
        resolved = spec.initialize(prices(price), day).instrument
        before = resolved.to_json()
        assert resolved.state.resolved_legs["A"] == sign
        with pytest.raises(RuntimeError, match="by zero"):
            resolved.rebalance(prices(100.0), day)
        assert resolved.to_json() == before
