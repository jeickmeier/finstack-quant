import json

import pytest

from finstack_quant.statements_analytics import ScoringDimension


@pytest.mark.parametrize("predictor", [None, "leverage"])
def test_scoring_dimension_optional_predictor_roundtrip(predictor: str | None) -> None:
    dimension = ScoringDimension("spread", "oas_bp", predictor, weight=1.0)
    assert dimension.x == predictor
    wire = json.loads(dimension.to_json())
    assert wire["x_extractor"] == (None if predictor is None else {"named": predictor})
    assert ScoringDimension.from_json(dimension.to_json()).x == predictor


def test_scoring_dimension_rejects_obsolete_predictor_vector() -> None:
    wire = {"label": "spread", "y_extractor": {"named": "oas_bp"}, "weight": 1.0}
    wire["x_extractors"] = [{"named": "leverage"}, {"named": "ebitda_margin"}]
    with pytest.raises(ValueError, match="x_extractors"):
        ScoringDimension.from_json(json.dumps(wire))
    with pytest.raises(TypeError):
        ScoringDimension("spread", "oas_bp", ["leverage"], weight=1.0)


def test_scoring_dimension_requires_weight_and_reads_rust_direction_default() -> None:
    """STMT-006: weight has no Rust default, so the binding does not invent one."""
    with pytest.raises(TypeError):
        ScoringDimension("spread", "oas_bp")  # type: ignore[call-arg]
    dimension = ScoringDimension("spread", "oas_bp", weight=0.5)
    assert dimension.weight == 0.5
    assert dimension.direction == "higher_is_cheap"


@pytest.mark.parametrize("bare", ["pe", "ev_ebitda", "not_a_field"])
def test_scoring_dimension_rejects_a_bare_non_field_name(bare: str) -> None:
    with pytest.raises(ValueError, match=f"'multiple:{bare}'.*'custom:{bare}'"):
        ScoringDimension("bare", bare, weight=1.0)


def test_scoring_dimension_explicit_forms_round_trip() -> None:
    dimension = ScoringDimension("pe", "custom:pe", "multiple:pe", weight=1.0)
    assert (dimension.y, dimension.x) == ("custom:pe", "multiple:pe")
    wire = json.loads(dimension.to_json())
    assert (wire["y_extractor"], wire["x_extractor"]) == ({"custom": "pe"}, {"multiple": "pe"})
