"""The bond quote set against its metrics, through the Python surface."""

from __future__ import annotations

import datetime
import json
import math

import pandas as pd
import pytest

from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.valuations.instruments import Bond, BondQuoteSet, compute_quotes, price_instrument

AS_OF = datetime.date(2025, 1, 15)
MARKET = (
    MarketContext()
    .insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))
    .insert(DiscountCurve.flat("USD-TREASURY", AS_OF, 0.04, "act_365f"))
    .insert(ForwardCurve.flat("USD-SOFR-3M", AS_OF, 0.04, "act_365f"))
)
QUOTE_METRICS = ("ytm", "ytw", "z_spread", "oas", "asw_par", "asw_market", "i_spread")


def _plain() -> Bond:
    spec = json.loads(Bond.example().to_json())
    spec["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {"asw_forward_curve_id": "USD-SOFR-3M", "asw_index_id": "USD-SOFR-3M"}
    }
    return Bond.from_json(json.dumps(spec))


def _quoted_json(bond: Bond, clean_price_pct: float) -> dict:
    spec = json.loads(bond.to_json())
    spec["instrument"]["spec"].setdefault("instrument_pricing_overrides", {}).setdefault("market_quotes", {})[
        "quoted_clean_price_pct"
    ] = clean_price_pct
    return spec


def _callable() -> Bond:
    spec = json.loads(Bond.example_callable().to_json())
    spec["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {
            "tree_model": "hull_white",
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.01,
            "tree_steps": 100,
            "asw_forward_curve_id": "USD-SOFR-3M",
            "asw_index_id": "USD-SOFR-3M",
        }
    }
    return Bond.from_json(json.dumps(spec))


@pytest.mark.parametrize(("bond", "clean"), [(_plain(), 98.5), (_callable(), 108.0)])
def test_each_field_is_the_priced_metric(bond: Bond, clean: float) -> None:
    quotes = compute_quotes(bond, MARKET, AS_OF, {"clean_price_pct": clean})
    assert quotes.clean_price_pct == clean
    result = price_instrument(_quoted_json(bond, clean), MARKET, AS_OF, metrics=list(QUOTE_METRICS))
    for name in QUOTE_METRICS:
        assert getattr(quotes, name) == result.get_metric(name), name


def test_a_quote_as_text_is_refused_and_its_loaded_dict_equals_the_dict() -> None:
    bond = Bond.example()
    assert json.loads(compute_quotes(bond, MARKET, AS_OF, json.loads('{"ytm": 0.05}')).to_json()) == json.loads(
        compute_quotes(bond, MARKET, AS_OF, {"ytm": 0.05}).to_json()
    )
    with pytest.raises(ValueError, match="invalid BondQuoteInput: unknown variant"):
        compute_quotes(bond, MARKET, AS_OF, '{"ytm": 0.05}')


def test_what_does_not_apply_is_none_and_round_trips() -> None:
    bond = Bond.example()
    quotes = compute_quotes(bond, MARKET, AS_OF, {"clean_price_pct": 98.5})
    # Offline semiannual IRR on 18 coupons from 16 Jan 2025 settlement.
    assert quotes.ytm == pytest.approx(0.04454157253545987, abs=1e-12)
    back = compute_quotes(bond, MARKET, AS_OF, {"ytm": 0.04454157253545987})
    # YTM_TOLERANCE is 1e-12 on the yield axis. Allow for conversion to a percentage price.
    assert back.clean_price_pct == pytest.approx(98.5, abs=1e-9)

    assert quotes.discount_margin is None
    assert json.loads(quotes.to_json())["discount_margin"] is None
    assert json.loads(BondQuoteSet.from_json(quotes.to_json()).to_json()) == json.loads(quotes.to_json())
    frame = quotes.to_pandas()
    assert len(frame) == 1
    assert frame["ytm"].iloc[0] == pytest.approx(0.04454157253545987, abs=1e-12)
    assert frame["ytm"].dtype == "float64"
    assert frame["discount_margin"].iloc[0] is pd.NA
    assert quotes.to_arrow().num_rows == 1
    assert quotes.to_polars().height == 1


@pytest.mark.parametrize(
    ("bond", "quote", "message"),
    [
        (Bond.example(), {"discount_margin": 0.01}, "requires a floating-rate bond"),
        (_callable(), {"z_spread": 0.01}, "requires an explicit quoted clean price"),
        (_callable(), {"asw_market": 0.01}, "ASW market pricing for option-bearing bond"),
        (Bond.example(), {"yield": 0.05}, "unknown variant"),
        (Bond.example(), {"ytm": 0.05, "ytw": 0.05}, "invalid BondQuoteInput"),
        (Bond.example(), {"ytm": math.nan}, "invalid BondQuoteInput"),
        (Bond.example(), 5, "invalid BondQuoteInput"),
    ],
)
def test_a_quote_the_bond_does_not_have_or_a_malformed_one_is_a_value_error(
    bond: Bond, quote: object, message: str
) -> None:
    with pytest.raises(ValueError, match=message):
        compute_quotes(bond, MARKET, AS_OF, quote)  # type: ignore[arg-type]


def test_a_missing_curve_is_a_key_error() -> None:
    with pytest.raises(KeyError):
        compute_quotes(Bond.example(), MarketContext(), AS_OF, {"ytm": 0.05})


def test_a_failed_metric_fails_the_whole_set() -> None:
    bond = Bond.example_callable()
    with pytest.raises(ValueError, match="bond quote metric 'oas'"):
        compute_quotes(bond, MARKET, AS_OF, {"clean_price_pct": 100.0})


def test_asset_swap_quote_uses_index_accrual_across_projection_clocks() -> None:
    state = json.loads(Bond.example().to_json())
    state["instrument"]["spec"].setdefault("instrument_pricing_overrides", {}).setdefault("model_config", {}).update(
        asw_forward_curve_id="PROJECTION", asw_index_id="USD-SOFR-3M"
    )
    bond = Bond.from_json(json.dumps(state))
    # Independent QuantLib US Settlement schedule from 16 Jan 2025.
    # Coupon PV 31.80276669959578, floating PV 38.15279199741658 at
    # 500bp over zero, ACT/360 cash accrual, 4% ACT/365F discounting.
    # Market ASW (Decision #2): P_clean = PV_bond / (DF(T) + PV_float) - AI.
    for clock in ("act_360", "act_365f"):
        market = MARKET.copy().insert(ForwardCurve.flat("PROJECTION", AS_OF, 0.0, clock))
        spread = compute_quotes(bond, market, AS_OF, {"asw_market": 0.05})
        assert spread.clean_price_pct == pytest.approx(94.10302060057026, abs=1e-10)
        quoted = compute_quotes(bond, market, AS_OF, {"clean_price_pct": 94.10302060057026})
        assert quoted.asw_market == pytest.approx(0.05, abs=1e-10)
