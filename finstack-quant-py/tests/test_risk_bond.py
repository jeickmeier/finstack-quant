"""Public principal-only quotes against the Rust test suite's offline Decimal worksheet."""

from copy import deepcopy
import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import Bond, compute_quotes

_CONTROLS = (
    Path(__file__).parents[2] / "finstack-quant/valuations/fixed-income/tests/bond/metrics/bond_quote_controls.json"
)
_DATA = json.loads(_CONTROLS.read_bytes())


def test_single_principal_yields() -> None:
    """Street compounds over four half-years and Moosmüller uses two simple years."""
    bond = Bond.from_json(json.dumps(_DATA["bond"]))
    market = MarketContext.from_json(json.dumps(_DATA["market"]))
    assert len(_DATA["yield_cases"]) == 5
    for row in _DATA["yield_cases"]:
        quotes = compute_quotes(bond, market, _DATA["as_of"], {"dirty_price_currency": row["dirty"]})
        assert quotes.ytm is not None
        assert quotes.moosmuller_ytm is not None
        assert abs(quotes.ytm - row["street"]) < row["limit"], row
        assert abs(quotes.moosmuller_ytm - row["moosmuller"]) < row["limit"], row


def test_annual_swaps_on_a_semiannual_bond() -> None:
    """Interpolate the two restated SOFR quotes at 2Y, including signed tiny rates."""
    bond = Bond.from_json(json.dumps(_DATA["bond"]))
    assert len(_DATA["spread_cases"]) == 3
    for row in _DATA["spread_cases"]:
        state = deepcopy(_DATA["market"])
        curve = state["curves"][0]
        curve["knot_points"] = row["knots"]
        curve["rate_calibration"]["quotes"][0]["swap"]["rate"] = row["one_year"]
        curve["rate_calibration"]["quotes"][1]["swap"]["rate"] = row["three_year"]
        market = MarketContext.from_json(json.dumps(state))
        quotes = compute_quotes(bond, market, _DATA["as_of"], {"clean_price_pct": 100.0})
        assert quotes.ytm == 0.0
        assert quotes.i_spread is not None
        assert abs(quotes.i_spread - row["expected"]) < row["limit"], row
        price = compute_quotes(bond, market, _DATA["as_of"], {"i_spread": row["input_spread"]})
        assert abs(price.clean_price_pct - row["clean_pct"]) < 8e-14, row


def test_invalid_annual_swap_rate_fails_the_spread_quote() -> None:
    state = deepcopy(_DATA["market"])
    state["curves"][0]["rate_calibration"]["quotes"][0]["swap"]["rate"] = -1.1
    market = MarketContext.from_json(json.dumps(state))
    bond = Bond.from_json(json.dumps(_DATA["bond"]))
    with pytest.raises(ValueError, match=r"i_spread.*at least -1"):
        compute_quotes(bond, market, _DATA["as_of"], {"clean_price_pct": 100.0})
