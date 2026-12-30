"""Goldens for valuation functions that do not price an instrument fixture."""

from __future__ import annotations

import json
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.models.correlation import CopulaSpec
from finstack_quant.valuations.instruments import expected_pool_loss, pool_loss_distribution, price_instrument

from .fixtures import load

if TYPE_CHECKING:
    from finstack_quant._wire.valuations import PoolLossParams

TRANCHE_INPUTS = (
    Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures/production_credit_tranche.json"
)
POOL_LOSS_CASES = load("valuations/production_tranche_loss_reference.json")["cases"]
DISTRIBUTION = load("valuations/pool_loss_distribution.json")


def _case_id(case: dict[str, Any]) -> str:
    pool = f"n{case['n']}-pd{case['pd']}-rho{case['correlation']}"
    return f"{pool}-cap{case['cap']}" if "cap" in case else pool


def _pool(case: dict[str, Any]) -> PoolLossParams:
    return {
        "num_constituents": case["n"],
        "default_probability": case["pd"],
        "recovery_rate": case["recovery"],
        "correlation": case["correlation"],
        "copula": CopulaSpec.gaussian(),
    }


@pytest.mark.parametrize("case", POOL_LOSS_CASES, ids=_case_id)
def test_expected_pool_loss_matches_scipy(case: dict[str, Any]) -> None:
    """Every pool reproduces the SciPy binomial and QUADPACK expected loss."""
    # Twice the pricer's absolute integration budget, as a fraction of pool notional.
    assert expected_pool_loss(_pool(case), case["cap"]) == pytest.approx(case["expected_loss"], rel=0, abs=2e-10)


@pytest.mark.parametrize("case", DISTRIBUTION["cases"], ids=_case_id)
def test_pool_loss_distribution_matches_scipy(case: dict[str, Any]) -> None:
    """Every default count carries the SciPy loss level and probability."""
    tolerance = DISTRIBUTION["tolerance"]
    distribution = pool_loss_distribution(_pool(case))
    assert distribution.losses == pytest.approx(case["losses"], rel=0, abs=tolerance["losses"])
    assert distribution.probabilities == pytest.approx(case["probabilities"], rel=0, abs=tolerance["probabilities"])


def test_priced_tranche_expected_loss_matches_scipy() -> None:
    """The tranche pricer reports the SciPy loss of a 125-name pool, in dollars."""
    inputs = json.loads(TRANCHE_INPUTS.read_text(encoding="utf-8"))
    result = price_instrument(
        inputs["instrument"],
        MarketContext.from_json(json.dumps(inputs["market"])),
        inputs["as_of"],
        "hazard_rate",
        ["expected_loss"],
    )
    # The first reference case, 0.004849053828078889, on USD 1 million of pool notional.
    assert result.get_metric("expected_loss") == pytest.approx(4849.053828078889, rel=0, abs=2e-4)
