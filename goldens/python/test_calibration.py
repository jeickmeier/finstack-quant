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
    reference = load("calibration/student_t_upfront.json")
    inputs, expected = reference["inputs"], reference["expected"]
    market = MarketContext.from_json(calibrate(inputs["envelope"]).market.to_json())
    instrument = inputs["instrument"]
    instrument["instrument"]["spec"]["upfront"] = None
    trade = CdsTranche.from_json(json.dumps(instrument))
    [step] = inputs["envelope"]["plan"]["steps"]
    value = price_instrument(trade, market, step["base_date"]).value.amount
    assert value == pytest.approx(expected["running_pv_usd"], abs=1e-10, rel=0)


def test_a_fra_strip_calibrates_to_its_closed_form_projection_factors() -> None:
    """Two FRA quotes fix three factors when factors are linear in time up to the first end date."""
    reference = load("calibration/fra_strip.json")
    inputs, expected = reference["inputs"], reference["expected"]
    market = MarketContext.from_json(calibrate(inputs["envelope"]).market.to_json())
    curve = market.get_forward(inputs["curve_id"])
    assert len(expected["factors"]) == 3
    for row in expected["factors"]:
        assert curve.df(row["date"]) == pytest.approx(row["factor"], abs=expected["tolerance"], rel=0)
