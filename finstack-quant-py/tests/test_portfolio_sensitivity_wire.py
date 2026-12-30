"""The factor-sensitivity matrix has one Rust-owned wire form in both hosts.

``SensitivityMatrix.to_json`` / ``from_json`` use the Rust
``SensitivityMatrixJson`` shape (``{base_currency, position_ids, factor_ids,
data}`` with nested rows), which is also what WASM ``computeFactorSensitivities``
returns and ``models.factor.risk.decomposeFactors`` accepts. The fixture below is asserted
identically by ``finstack-quant-wasm/tests/facade/portfolio.test.mjs``.
"""

from __future__ import annotations

import json

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
from finstack_quant.models.factor.risk import RiskMeasure, decompose_factors
from finstack_quant.portfolio import Portfolio, compute_factor_sensitivities

SENSITIVITY_WIRE = {
    "base_currency": "USD",
    "position_ids": ["A", "B"],
    "factor_ids": ["F1", "F2"],
    "data": [[1.0, 2.0], [3.0, -1.0]],
}
SENSITIVITY_COVARIANCE = {"factor_ids": ["F1", "F2"], "n": 2, "data": [0.04, 0.01, 0.01, 0.09]}


def test_wire_round_trips_exactly_and_decomposes_like_wasm() -> None:
    matrix = SensitivityMatrix.from_json(json.dumps(SENSITIVITY_WIRE))
    assert json.loads(matrix.to_json()) == SENSITIVITY_WIRE
    assert matrix.position_deltas(1) == [3.0, -1.0]

    variance = decompose_factors(matrix, SENSITIVITY_COVARIANCE)
    typed_covariance = FactorCovarianceMatrix(["F1", "F2"], [[0.04, 0.01], [0.01, 0.09]])
    assert decompose_factors(matrix, covariance=typed_covariance).to_json() == variance.to_json()
    # exposures e = [4, 1]; e' S e = 16*0.04 + 2*4*0.01 + 0.09 = 0.81
    assert variance.total_risk == pytest.approx(0.81, abs=1e-12)
    assert variance.measure.kind == "variance"
    assert variance.measure.confidence is None
    assert len(variance.position_factor_contributions) == 4
    assert variance.position_residual_contributions == []


@pytest.mark.parametrize(
    ("measure", "expected_kind", "expected_confidence"),
    [
        ({"var": {"confidence": 0.99}}, "var", 0.99),
        ({"expected_shortfall": {"confidence": 0.975}}, "expected_shortfall", 0.975),
        ("volatility", "volatility", None),
    ],
)
def test_measure_keeps_its_serde_form(measure: object, expected_kind: str, expected_confidence: float | None) -> None:
    matrix = SensitivityMatrix.from_json(json.dumps(SENSITIVITY_WIRE))
    decomposition = decompose_factors(matrix, SENSITIVITY_COVARIANCE, measure)
    assert decomposition.measure.kind == expected_kind
    assert decomposition.measure.confidence == expected_confidence
    assert json.loads(decomposition.measure.to_json()) == measure
    assert json.loads(decomposition.to_json())["measure"] == measure


@pytest.mark.parametrize(
    ("wire", "message"),
    [
        ({**SENSITIVITY_WIRE, "data": [[1.0, 2.0]]}, r"1 row\(s\) but position_ids declares 2"),
        ({**SENSITIVITY_WIRE, "data": [[1.0, 2.0], [3.0]]}, r"row 1 has 1 element\(s\)"),
        ({**SENSITIVITY_WIRE, "n_factors": 2}, r"unknown field `n_factors`"),
        ({**SENSITIVITY_WIRE, "base_currency": "NOT_A_CCY"}, r"NOT_A_CCY"),
        ({**SENSITIVITY_WIRE, "data": [1.0, 2.0, 3.0, -1.0]}, r"invalid type"),
    ],
)
def test_malformed_wire_raises_value_error(wire: dict[str, object], message: str) -> None:
    with pytest.raises(ValueError, match=message):
        SensitivityMatrix.from_json(json.dumps(wire))


def test_engine_output_uses_the_wire_form() -> None:
    book = Portfolio.builder("book", "EUR", "2025-01-15").build()
    matrix = compute_factor_sensitivities(book, [], MarketContext(), "2025-01-15")
    assert json.loads(matrix.to_json()) == {
        "base_currency": "EUR",
        "position_ids": [],
        "factor_ids": [],
        "data": [],
    }


def test_typed_tail_measure_matches_its_canonical_wire() -> None:
    matrix = SensitivityMatrix.from_json(json.dumps(SENSITIVITY_WIRE))
    measure = RiskMeasure.expected_shortfall(0.975)
    typed = decompose_factors(matrix, SENSITIVITY_COVARIANCE, measure)
    wire = decompose_factors(matrix, SENSITIVITY_COVARIANCE, {"expected_shortfall": {"confidence": 0.975}})
    assert typed.to_json() == wire.to_json()
    with pytest.raises(ValueError, match="confidence"):
        RiskMeasure.var(1.0)


def test_typed_factor_inputs_match_their_canonical_serialization() -> None:
    from finstack_quant.core.market_data import DiscountCurve
    from finstack_quant.models.factor import FactorDefinition, MarketMapping

    book = Portfolio.builder("book", "USD", "2025-01-15").build()
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f"))
    factor = FactorDefinition("usd_rates", "rates", MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"))
    matrix = compute_factor_sensitivities(book, [factor], market, "2025-01-15")
    rebuilt = compute_factor_sensitivities(book, [json.loads(factor.to_json())], market, "2025-01-15")
    assert matrix.factor_ids == ["usd_rates"]
    assert matrix.to_json() == rebuilt.to_json()
