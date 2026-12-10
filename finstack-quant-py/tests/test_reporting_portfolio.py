from __future__ import annotations

import datetime as dt
import json

import pytest

from finstack_quant.reporting import portfolio_tearsheet
from finstack_quant.reporting.document import TearSheet

_VAL = {
    "as_of": "2025-01-15",
    "position_values": {
        "POS-1": {
            "position_id": "POS-1",
            "entity_id": "FUND-1",
            "value_native": {"amount": "998782.54", "currency": "USD"},
            "value_base": {"amount": "998782.54", "currency": "USD"},
            "metric_scale": 1.0,
            "risk_metrics_complete": True,
        },
        "POS-2": {
            "position_id": "POS-2",
            "entity_id": "FUND-2",
            "value_native": {"amount": "1994539.05", "currency": "USD"},
            "value_base": {"amount": "1994539.05", "currency": "USD"},
            "metric_scale": 1.0,
            "risk_metrics_complete": True,
        },
    },
    "total_base_currency": {"amount": "2993321.59", "currency": "USD"},
    "by_entity": {
        "FUND-1": {"amount": "998782.54", "currency": "USD"},
        "FUND-2": {"amount": "1994539.05", "currency": "USD"},
    },
    "fx_collapse_policy": "CashflowDate",
}
_METRICS = {
    "aggregated": {
        "dv01": {
            "metric_id": "dv01",
            "basis": {"aggregation": "native_money", "shock": "direct_rate"},
            "currency": "USD",
            "total": 250.0,
            "by_entity": {"FUND-1": 100.0, "FUND-2": 150.0},
        },
        "theta": {
            "metric_id": "theta",
            "basis": {"aggregation": "theta_period_money", "shock": "none"},
            "currency": "USD",
            "theta_period_days": 1.0,
            "total": 410.06,
            "by_entity": {"FUND-1": 136.82, "FUND-2": 273.23},
        },
        "bucketed_dv01::USD-OIS::1y": {
            "metric_id": "bucketed_dv01::USD-OIS::1y",
            "basis": {"aggregation": "native_money", "shock": "direct_rate"},
            "currency": "USD",
            "total": 40.0,
            "by_entity": {},
        },
        "bucketed_dv01::USD-OIS::5y": {
            "metric_id": "bucketed_dv01::USD-OIS::5y",
            "basis": {"aggregation": "native_money", "shock": "direct_rate"},
            "currency": "USD",
            "total": 120.0,
            "by_entity": {},
        },
        "bucketed_dv01::USD-OIS::10y": {
            "metric_id": "bucketed_dv01::USD-OIS::10y",
            "basis": {"aggregation": "native_money", "shock": "direct_rate"},
            "currency": "USD",
            "total": 90.0,
            "by_entity": {},
        },
    },
    "by_position": {},
}
_CASHFLOWS = {
    "events": [],
    "by_position": {},
    "position_summaries": {},
    "issues": [],
    "fx_collapse_policy": "cip_forward",
    "by_date": {
        "2025-04-15": {"USD": {"fixed": {"amount": "1011250", "currency": "USD"}}},
        "2025-01-15": {"USD": {"notional": {"amount": "-3000000", "currency": "USD"}}},
        "2025-07-15": {"USD": {"fixed": {"amount": "2050277.78", "currency": "USD"}}},
    },
}


def test_portfolio_tearsheet_renders_all_sections() -> None:
    ts = portfolio_tearsheet(_VAL, metrics=_METRICS, cashflows=_CASHFLOWS, generated=dt.date(2026, 6, 23))
    assert isinstance(ts, TearSheet)
    html = ts.to_html()
    assert "Total Value" in html
    assert "Holdings" in html
    assert "POS-2" in html
    assert "Exposure by Entity" in html
    assert "FUND-1" in html
    assert "Aggregated Sensitivities" in html
    assert "DV01" in html
    assert "Tenor Risk Profile" in html
    assert "Cashflow Ladder" in html


def test_portfolio_tearsheet_refuses_json_text() -> None:
    with pytest.raises(TypeError, match="valuation must be a typed contract or a dict; got str"):
        portfolio_tearsheet(json.dumps(_VAL), generated=dt.date(2026, 6, 23))
    html = portfolio_tearsheet(json.loads(json.dumps(_VAL)), generated=dt.date(2026, 6, 23)).to_html()
    assert "Holdings" in html


def test_portfolio_tearsheet_optional_sections_omitted() -> None:
    html = portfolio_tearsheet(_VAL, generated=dt.date(2026, 6, 23)).to_html()
    assert "Holdings" in html
    assert "Aggregated Sensitivities" not in html
    assert "Cashflow Ladder" not in html


def test_portfolio_tearsheet_deterministic() -> None:
    a = portfolio_tearsheet(_VAL, metrics=_METRICS, generated=dt.date(2026, 6, 23)).to_html()
    b = portfolio_tearsheet(_VAL, metrics=_METRICS, generated=dt.date(2026, 6, 23)).to_html()
    assert a == b


def test_portfolio_tearsheet_rejects_unknown_section() -> None:
    with pytest.raises(ValueError, match="unknown section"):
        portfolio_tearsheet(_VAL, sections=["holdings", "nope"])


def test_portfolio_tearsheet_typed_inputs_match_canonical_dictionaries(monkeypatch: pytest.MonkeyPatch) -> None:
    from finstack_quant.portfolio import PortfolioCashflows, PortfolioMetrics

    metrics = PortfolioMetrics.from_json(json.dumps(_METRICS))
    cashflows = PortfolioCashflows.from_json(json.dumps(_CASHFLOWS))
    generated = dt.date(2026, 6, 23)
    sections = ["cashflows", "buckets", "holdings", "sensitivities"]
    wire = portfolio_tearsheet(
        _VAL, metrics=_METRICS, cashflows=_CASHFLOWS, sections=sections, generated=generated
    ).to_html()

    def reject_dump(*_args: object, **_kwargs: object) -> str:
        raise AssertionError("Typed reporting inputs should not be serialized to JSON")

    monkeypatch.setattr(json, "dumps", reject_dump)
    typed = portfolio_tearsheet(_VAL, metrics=metrics, cashflows=cashflows, sections=sections, generated=generated)
    assert [section.title for section in typed.sections] == [
        "Cashflow Ladder",
        "Tenor Risk Profile",
        "Holdings",
        "Aggregated Sensitivities",
    ]
    plot = typed.sections[0].body
    assert plot.index('data-label="2025-01-15"') < plot.index('data-label="2025-04-15"')
    assert typed.to_html() == wire


def test_portfolio_tearsheet_omits_missing_fx_policy() -> None:
    report = portfolio_tearsheet({**_VAL, "fx_collapse_policy": None}, sections=[])
    assert report.meta_lines == ["Base USD"]


def test_portfolio_tearsheet_real_portfolio() -> None:
    # Exercises the real typed valuation path, including decimal-string Money.
    from datetime import date

    from finstack_quant.core.market_data import DiscountCurve, MarketContext
    from finstack_quant.portfolio import Portfolio, value_portfolio

    mc = MarketContext()
    mc.insert(
        DiscountCurve(
            "USD-OIS",
            date(2025, 1, 15),
            [(0.0, 1.0), (0.25, 0.9875), (1.0, 0.95), (5.0, 0.75)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    spec = {
        "id": "demo",
        "as_of": "2025-01-15",
        "base_currency": "USD",
        "entities": {"FUND-1": {"id": "FUND-1"}},
        "positions": [
            {
                "position_id": "POS-1",
                "entity_id": "FUND-1",
                "instrument_id": "DEP-1",
                "instrument_spec": {
                    "type": "deposit",
                    "spec": {
                        "id": "DEP-1",
                        "notional": {"amount": "1000000", "currency": "USD"},
                        "start_date": "2025-01-15",
                        "maturity": "2025-04-15",
                        "day_count": "act_360",
                        "fixed_rate": "0.045",
                        "discount_curve_id": "USD-OIS",
                        "attributes": {},
                    },
                },
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    }
    valuation = value_portfolio(Portfolio.from_json(json.dumps(spec)), mc)
    html = portfolio_tearsheet(valuation, generated=dt.date(2026, 6, 23)).to_html()
    assert "Holdings" in html
    assert "POS-1" in html


def test_portfolio_tearsheet_preserves_multicurve_bucket_labels() -> None:
    metrics = {
        "aggregated": {
            "bucketed_dv01::USD-OIS::5y": {
                "metric_id": "bucketed_dv01::USD-OIS::5y",
                "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                "currency": "USD",
                "total": 120.0,
                "by_entity": {},
            },
            "bucketed_dv01::EUR-OIS::5y": {
                "metric_id": "bucketed_dv01::EUR-OIS::5y",
                "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                "currency": "USD",
                "total": 80.0,
                "by_entity": {},
            },
        },
        "by_position": {},
    }
    html = portfolio_tearsheet(_VAL, metrics=metrics, sections=["buckets"], generated=dt.date(2026, 6, 23)).to_html()
    assert "USD-OIS · 5y" in html
    assert "EUR-OIS · 5y" in html


def test_tearsheet_discloses_basis_and_coverage_for_subtotals() -> None:
    metric = _METRICS["aggregated"]["dv01"]
    curve = {**metric, "missing_positions": ["POS-2"]}
    workout = {**metric, "basis": {"aggregation": "native_money", "shock": "workout_yield"}}
    metrics = {"aggregated": {}, "by_position": {}, "subtotals": {"dv01": [curve, workout]}}
    html = portfolio_tearsheet(_VAL, metrics=metrics, sections=["sensitivities"]).to_html()
    assert "Missing POS-2" in html
    assert "workout yield" in html
    assert "direct rate" in html
    assert "Separate basis" in html


def test_tearsheet_shows_incomplete_bucket_only_as_a_subtotal() -> None:
    key = "bucketed_dv01::USD-OIS::5y"
    bucket = {**_METRICS["aggregated"][key], "missing_positions": ["POS-2"]}
    metrics = {"aggregated": {}, "by_position": {}, "subtotals": {key: [bucket]}}
    html = portfolio_tearsheet(_VAL, metrics=metrics, sections=["buckets"]).to_html()
    assert "Missing POS-2" in html
    assert "USD-OIS · 5y" in html
    assert "Subtotal" in html
    assert "Bucketed DV01 by tenor" not in html


def test_holdings_list_failed_risk_without_changing_the_mark() -> None:
    valuation = json.loads(json.dumps(_VAL))
    valuation["degraded_positions"] = ["POS-1"]
    valuation["position_values"]["POS-1"].update(risk_metrics_complete=False, risk_error="theta failed")
    html = portfolio_tearsheet(valuation, sections=["holdings"]).to_html()
    assert "POS-1 (risk withheld)" in html
    assert "theta failed" in html
    assert "998,782.54" in html
