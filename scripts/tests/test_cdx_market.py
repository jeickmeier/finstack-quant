"""The CDX replay must return the standard valuations price and registered metrics unchanged."""

from copy import deepcopy
from decimal import Decimal
import json

import pytest

from finstack_quant.valuations.instruments import price_instrument
from goldens.generators.bloomberg.cdx_market import IG46, _calibrate, _rows


@pytest.mark.parametrize("path", sorted(IG46.parent.glob("cdx_*.json")), ids=lambda path: path.stem)
def test_cdx_replay_returns_direct_instrument_results(path) -> None:
    """Remove ticket identity and replace the comparators to catch any dependency on screen values."""
    ticket = json.loads(path.read_text())
    market = _calibrate(ticket["market"]["envelope"])
    instrument = deepcopy(ticket["instrument"])
    spec = instrument["instrument"]["spec"]
    assert "spread_model" not in spec
    spec["attributes"] = {"tags": [], "meta": {}}
    spec["id"] = "INDEX-OPTION"
    as_of = ticket["metadata"]["valuation_date"]
    keys = [key for key in ticket["expected"] if key != "npv"]
    native = price_instrument(instrument, market, as_of, model=ticket["model"], metrics=keys)
    spec["spread_model"] = "dated"
    dated = price_instrument(instrument, market, as_of, model=ticket["model"])

    ticket["expected"] = dict.fromkeys(ticket["expected"], 0.0)
    rows = {row["metric"]: row for row in _rows(ticket, "replay", market)}
    assert rows.keys() == ticket["expected"].keys()
    summary = rows["npv"]
    meta = ticket["instrument"]["instrument"]["spec"]["attributes"]["meta"]
    assert summary["vol_pct"] == Decimal(meta["spread_vol_pct"])
    assert summary["strike_price_pct"] == meta.get("strike_price_pct")
    if "strike_spread_bp" in meta:
        assert summary["strike_bp"] == Decimal(meta["strike_spread_bp"])
    assert summary["actual"] == pytest.approx(native.price, rel=1e-11, abs=1e-8)
    assert summary["dated_npv_usd"] == pytest.approx(dated.price, rel=1e-11, abs=1e-8)
    for metric in keys:
        assert rows[metric]["actual"] == pytest.approx(native.metrics[metric], rel=1e-11, abs=1e-8)
