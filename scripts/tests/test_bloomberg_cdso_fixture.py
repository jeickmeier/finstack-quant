"""Check archived CDX terms, market inputs and Bloomberg comparison limits."""

import json

from scripts.golden.bloomberg.cdx_market import IG46, _series47_fixtures


def _spec(ticket):
    return ticket["instrument"]["instrument"]["spec"]


def _tickets(index, count):
    return {int(_spec(f)["attributes"]["meta"]["screen_number"]): f for f in _series47_fixtures(index, count)}


def _bounds(ticket):
    return {key: (tol["abs"], tol.get("rel")) for key, tol in ticket["tolerances"].items()}


def test_cdso_observations_use_declared_tolerances() -> None:
    """The HY screens report forward prices, so only IG has a spread comparator."""
    ig46 = json.loads(IG46.read_text())
    bounds = {
        "npv": (6.0, 0.0015),
        "par_spread": (0.07, 1e-6),
        "delta": (0.001, 1e-6),
        "gamma": (0.005, None),
        "vega": (25.0, 0.01),
        "dv01": (35.0, 1e-6),
        "cs01": (650.0, None),
        "theta": (55.0, None),
    }
    assert _bounds(ig46) == {**bounds, "par_spread": (0.35, 1e-6)}
    assert ig46["expected"].keys() == bounds.keys()
    for ticket in _series47_fixtures("IG", 12):
        assert _bounds(ticket) == bounds
        assert ticket["expected"].keys() == bounds.keys()
    del bounds["par_spread"]
    bounds["npv"] = (6.0, 0.0025)
    bounds["dv01"] = (100.0, 1e-6)
    for ticket in _series47_fixtures("HY", 7):
        assert _bounds(ticket) == bounds
        assert ticket["expected"].keys() == bounds.keys()


def test_ig46_original_market_inputs() -> None:
    """Retain the original ticket's displayed volatility and single CDSW quote."""
    ticket = json.loads(IG46.read_text())
    spec = _spec(ticket)
    assert spec["instrument_pricing_overrides"]["market_quotes"]["implied_volatility"] == 0.3663
    assert spec["attributes"]["meta"]["spread_vol_pct"] == "36.63"
    assert spec["strike_index_factor"] == spec["index_factor"] == 1.0
    envelope = ticket["market"]["envelope"]
    discount, _ = envelope["plan"]["steps"]
    assert discount["overnight_projection"]["index_id"] == "USD-ISDA-OIS"
    assert discount["interpolation"] == "log_linear"
    assert all(vol == 0.3663 for vol in envelope["prior_market"][0]["vols_row_major"])
    (quote,) = [row for row in envelope["market_data"] if row["kind"] == "cds_quote"]
    assert quote["type"] == "cds_quoted_spread"
    assert quote["coupon_bp"] == 100
    assert quote["pillar"] == {"date": "2031-06-20"}
    assert quote["spread_bp"] == 53.6264


def test_ig47_observations_and_mid_quotes() -> None:
    """Keep separate captures even where the displayed inputs coincide."""
    tickets = _tickets("IG", 12)
    assert tickets.keys() == {1, 2, 3, 4, 5, 6, 10, 17, 18, 19, 20, 21}
    for ticket in tickets.values():
        spec = _spec(ticket)
        meta = spec["attributes"]["meta"]
        assert meta["premium_settlement_date"] == "2026-12-21"
        assert meta["underlying_spread_bp"] == "61.8500"
        assert "spread" in spec["strike"]
        assert ticket["expected"]["par_spread"] == float(meta["atm_forward_bp"])
    assert _spec(tickets[3])["strike"] != _spec(tickets[4])["strike"]
    assert tickets[10]["expected"]["npv"] != tickets[21]["expected"]["npv"]
    quotes = tickets[21]["market"]["envelope"]["market_data"]
    credit = [q for q in quotes if q["kind"] == "cds_quote"]
    assert all(q["type"] == "cds_quoted_spread" and q["coupon_bp"] == 100 for q in credit)
    assert [q["spread_bp"] for q in credit] == [17.75, 17.75, 29.74, 40.575, 51.2125, 61.85, 77.81, 101.625]


def test_hy47_observations_and_mid_quotes() -> None:
    """Check price units and distinguish the two receivers at 99.8950."""
    tickets = _tickets("HY", 7)
    assert tickets.keys() == {1, 2, 3, 7, 8, 9, 10}
    assert _spec(tickets[1])["strike"] == _spec(tickets[2])["strike"]
    assert _spec(tickets[1])["instrument_pricing_overrides"] != _spec(tickets[2])["instrument_pricing_overrides"]
    for ticket in tickets.values():
        spec = _spec(ticket)
        meta = spec["attributes"]["meta"]
        assert meta["premium_settlement_date"] == "2026-12-21"
        assert spec["underlying_is_index"]
        assert spec["coupon_bp"] == "500"
        assert spec["recovery_rate"] == 0.30
        assert spec["strike"] == {"clean_price_pct": meta["strike_price_pct"]}
        assert meta["atm_forward_price_pct"] == "103.4787"
        assert meta["underlying_price_pct"] == "104.6872"
        assert meta["excluded_20270620_price_pct"] == "103.6726"
    envelope = tickets[7]["market"]["envelope"]
    assert envelope["plan"]["settings"]["hazard_curve"]["index_settlement"] is True
    credit = [q for q in envelope["market_data"] if q["kind"] == "cds_quote"]
    assert all(q["type"] == "cds_upfront" and q["upfront_basis"] == "clean" for q in credit)
    assert all(q["coupon_bp"] == 500 and q["recovery_rate"] == 0.30 for q in credit)
    assert [q["pillar"]["date"] for q in credit] == [f"20{y}-12-20" for y in (27, 28, 29, 30, 31, 33, 36)]
    assert [q["upfront_fraction"] for q in credit] == [-0.036726] * 3 + [-0.041799, -0.046872, -0.056398, -0.074072]
