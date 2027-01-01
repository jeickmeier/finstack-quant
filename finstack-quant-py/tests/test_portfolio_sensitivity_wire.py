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
BASIS = {
    "reporting_currency": "USD",
    "horizon_years": 1.0,
    "sensitivity_units": ["rates_bp", "equity_pct"],
    "covariance_units": ["rates_bp", "equity_pct"],
}
SENSITIVITY_COVARIANCE = {"factor_ids": ["F1", "F2"], "n": 2, "data": [0.04, 0.01, 0.01, 0.09]}


def test_wire_round_trips_exactly_and_decomposes_like_wasm() -> None:
    matrix = SensitivityMatrix.from_json(json.dumps(SENSITIVITY_WIRE))
    assert matrix.sensitivity_units is None
    assert json.loads(matrix.to_json()) == SENSITIVITY_WIRE
    assert matrix.position_deltas(1) == [3.0, -1.0]

    variance = decompose_factors(matrix, SENSITIVITY_COVARIANCE, "variance", BASIS)
    typed_covariance = FactorCovarianceMatrix(["F1", "F2"], [[0.04, 0.01], [0.01, 0.09]])
    assert (
        decompose_factors(matrix, covariance=typed_covariance, risk_measure="variance", basis=BASIS).to_json()
        == variance.to_json()
    )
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
    decomposition = decompose_factors(matrix, SENSITIVITY_COVARIANCE, measure, BASIS)
    assert decomposition.measure.kind == expected_kind
    assert decomposition.measure.confidence == expected_confidence
    assert json.loads(decomposition.measure.to_json()) == measure
    assert json.loads(decomposition.to_json())["measure"] == measure


@pytest.mark.parametrize(
    ("wire", "message"),
    [
        ({**SENSITIVITY_WIRE, "data": [[1.0, 2.0]]}, r"1 row\(s\) but position_ids declares 2"),
        ({**SENSITIVITY_WIRE, "data": [[1.0, 2.0], [3.0]]}, r"row 1 has 1 element\(s\)"),
        ({**SENSITIVITY_WIRE, "position_ids": ["A", "A"]}, "duplicate position id"),
        ({**SENSITIVITY_WIRE, "position_ids": ["A", " "]}, "blank position id"),
        ({**SENSITIVITY_WIRE, "factor_ids": ["F1", "F1"]}, "duplicate factor id"),
        ({**SENSITIVITY_WIRE, "factor_ids": ["", "F2"]}, "blank factor id"),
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
        "sensitivity_units": [],
        "position_ids": [],
        "factor_ids": [],
        "data": [],
    }


def test_typed_tail_measure_matches_its_canonical_wire() -> None:
    matrix = SensitivityMatrix.from_json(json.dumps(SENSITIVITY_WIRE))
    measure = RiskMeasure.expected_shortfall(0.975)
    typed = decompose_factors(matrix, SENSITIVITY_COVARIANCE, measure, BASIS)
    wire = decompose_factors(matrix, SENSITIVITY_COVARIANCE, {"expected_shortfall": {"confidence": 0.975}}, BASIS)
    # The annual standard deviation is 0.9 USD. At 97.5% confidence the
    # normal tail mean per unit of volatility is -2.337802792201414.
    assert typed.total_risk == pytest.approx(-2.1040225129812726, abs=1e-12)
    assert typed.to_json() == wire.to_json()
    with pytest.raises(ValueError, match="confidence"):
        RiskMeasure.var(1.0)


def test_typed_factor_inputs_match_their_canonical_serialization() -> None:
    from finstack_quant.core.market_data import DiscountCurve
    from finstack_quant.models.factor import FactorDefinition, MarketMapping

    book = Portfolio.builder("book", "USD", "2025-01-15").build()
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f"))
    factor = FactorDefinition("usd_rates", "rates", MarketMapping.curve_parallel(["USD-OIS"], "rate_bp"))
    matrix = compute_factor_sensitivities(book, [factor], market, "2025-01-15", bump_config={"rates_bp": 1.0})
    rebuilt = compute_factor_sensitivities(
        book, [json.loads(factor.to_json())], market, "2025-01-15", bump_config={"rates_bp": 1.0}
    )
    assert matrix.factor_ids == ["usd_rates"]
    assert json.loads(matrix.to_json())["sensitivity_units"] == ["rates_bp"]
    assert matrix.to_json() == rebuilt.to_json()


def test_original_hazard_coordinate_cannot_be_relabelled_as_a_spread() -> None:
    raw = {
        "base_currency": "USD",
        "position_ids": ["bond"],
        "factor_ids": ["H"],
        "sensitivity_units": ["hazard_bp"],
        "data": [[-2.0]],
    }
    matrix = SensitivityMatrix.from_json(json.dumps(raw))
    assert matrix.sensitivity_units == ["hazard_bp"]
    assert json.loads(matrix.to_json()) == raw
    covariance = FactorCovarianceMatrix(["H"], [[9.0]])
    hazard = {**BASIS, "sensitivity_units": ["hazard_bp"], "covariance_units": ["hazard_bp"]}
    # A two-dollar delta with three hazard bp of standard deviation has six dollars of volatility.
    assert decompose_factors(matrix, covariance, "volatility", hazard).total_risk == 6.0
    wrong = {**BASIS, "sensitivity_units": ["credit_bp"], "covariance_units": ["credit_bp"]}
    with pytest.raises(ValueError, match="original shock units"):
        decompose_factors(matrix, covariance, "volatility", wrong)
    with pytest.raises(ValueError, match="sensitivity_units"):
        SensitivityMatrix.from_json(json.dumps({**raw, "sensitivity_units": []}))


def test_explicit_basis_and_signed_hedge_are_preserved() -> None:
    # FACTOR-005. q = (1.2, 0.6) in factor order, sensitivity row (2, -1).
    matrix = SensitivityMatrix.from_json(
        '{"base_currency":"USD","position_ids":["hedged"],"factor_ids":["F1","F2"],"data":[[2,-1]]}'
    )
    covariance = FactorCovarianceMatrix(["F1", "F2"], [[1, 0.8], [0.8, 1]])
    risk = decompose_factors(matrix, covariance, "variance", BASIS)
    assert risk.basis == BASIS
    assert risk.systematic_variance == pytest.approx(1.8, abs=1e-14)
    assert [r.variance_contribution for r in risk.factor_contributions] == pytest.approx([2.4, -0.6], abs=1e-14)
    assert [r.variance_derivative for r in risk.factor_contributions] == pytest.approx([2.4, 1.2], abs=1e-14)
    for invalid in [
        {"reporting_currency": "EUR"},
        {"covariance_units": ["equity_pct", "rates_bp"]},
        {"horizon_years": -1.0},
        {"horizon_years": 0.0},
    ]:
        with pytest.raises(ValueError, match=r"currency|coordinates|horizon"):
            decompose_factors(matrix, covariance, "variance", {**BASIS, **invalid})


def test_factor_definition_enforces_shock_coordinates() -> None:
    from finstack_quant.models.factor import FactorDefinition, MarketMapping

    mapping = MarketMapping.vol_shift(["SPX"])
    factor = FactorDefinition("implied", "volatility", mapping)
    assert json.loads(factor.to_json())["market_mapping"] == {"vol_shift": {"vol_surface_ids": ["SPX"]}}
    assert (
        FactorDefinition("spread", "credit", MarketMapping.assignment_credit()).market_mapping.kind
        == "assignment_credit"
    )
    for invalid in (mapping, MarketMapping.assignment_credit(), MarketMapping.curve_parallel(["USD-OIS"], "percent")):
        with pytest.raises(ValueError, match="usd_rates"):
            FactorDefinition("usd_rates", "rates", invalid)


def test_configuration_requires_explicit_measure_horizon_and_active_steps() -> None:
    from finstack_quant.models.factor import FactorModelConfig
    from finstack_quant.portfolio import FactorModel

    config = {
        "factors": [
            {
                "id": "rates",
                "factor_type": "rates",
                "market_mapping": {"curve_parallel": {"curve_ids": ["USD-OIS"], "units": "rate_bp"}},
            }
        ],
        "covariance": {"factor_ids": ["rates"], "n": 1, "data": [1.0]},
        "matching": {"mapping_table": [{"factor_id": "rates", "attribute_filter": {}, "dependency_filter": {}}]},
        "risk_measure": "variance",
        "horizon_years": 0.25,
    }
    for required in ["risk_measure", "horizon_years"]:
        incomplete = dict(config)
        del incomplete[required]
        with pytest.raises(ValueError, match=required):
            FactorModelConfig.from_json(json.dumps(incomplete))

    with pytest.raises(ValueError, match="missing explicit bump"):
        FactorModel.from_config(FactorModelConfig.from_json(json.dumps(config)))
    with pytest.raises(ValueError, match="unknown bump factor ID"):
        FactorModelConfig.from_json(
            json.dumps({**config, "bump_config": {"rates_bp": 1.0, "overrides": {"missing": 1.0}}})
        )


@pytest.mark.parametrize(("delta", "exponent"), [(2.409919865102884e-181, -1199), (4.149515568880993e180, 1201)])
def test_scaled_variance_is_distinct_from_reported_volatility(delta: float, exponent: int) -> None:
    # Exact powers of two. With unit shock variance the volatility is 2^(±600)
    # and the allocation is 2^(±1200), outside the binary64 exponent range.
    matrix = SensitivityMatrix.from_json(
        json.dumps({"base_currency": "USD", "position_ids": ["A"], "factor_ids": ["F"], "data": [[delta]]})
    )
    covariance = FactorCovarianceMatrix(["F"], [[1]])
    basis = {
        "reporting_currency": "USD",
        "horizon_years": 1,
        "sensitivity_units": ["rates_bp"],
        "covariance_units": ["rates_bp"],
    }
    result = decompose_factors(matrix, covariance, "volatility", basis)
    assert result.total_risk == delta
    assert result.systematic_variance == {"significand": 0.5, "exponent": exponent}
    assert result.factor_contributions[0].variance_contribution == {"significand": 0.5, "exponent": exponent}
    assert result.position_factor_contributions[0].variance_contribution == {"significand": 0.5, "exponent": exponent}
