"""Goldens for trades priced on calibrated markets."""

from __future__ import annotations

import json

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import CdsTranche, price_instrument

from .fixtures import load


def test_a_tranche_on_the_student_t_fit_is_worth_its_discounted_cash_upfront() -> None:
    """The running-only trade is worth the quoted cash discounted from its settlement date."""
    reference = load("calibration/quote_replay.json")
    inputs, expected = reference["inputs"]["student_t"], reference["expected"]["student_t"]
    market = MarketContext.from_json(calibrate(inputs["envelope"]).market.to_json())
    instrument = inputs["instrument"]
    instrument["instrument"]["spec"]["upfront"] = None
    trade = CdsTranche.from_json(json.dumps(instrument))
    [step] = inputs["envelope"]["plan"]["steps"]
    value = price_instrument(trade, market, step["base_date"]).value.amount
    assert value == pytest.approx(expected["running_pv_usd"], abs=1e-10, rel=0)
