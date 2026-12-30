"""Public Python controls for the shared econometric workflows."""

from __future__ import annotations

import json
from typing import Any

import numpy as np
import pytest

from finstack_quant import econ


def _example(name: str) -> Any:
    return json.loads(econ.schema.get(f"{name}_spec.schema.json"))["examples"][0]


@pytest.mark.parametrize(
    ("operation", "schema"),
    [
        ("prepare_sample", "preparation"),
        ("restore_sample", "restoration"),
        ("matrix_diagnostics", "matrix_diagnostics"),
        ("bounded_regression", "bounded_regression"),
        ("expectation", "expectation"),
        ("generate_sample", "generator"),
        ("dataset", "dataset"),
        ("report", "report"),
        ("citations", "citation"),
        ("study_archive", "study_archive"),
        ("exhibit", "exhibit"),
    ],
)
def test_shared_wire_contracts_and_type_errors(operation: str, schema: str) -> None:
    run = getattr(econ, operation)
    spec = _example(schema)
    assert json.loads(econ.schema.validate(f"{schema}_spec.schema.json", json.dumps(spec, allow_nan=False))) == []
    fit = run(spec)
    document = fit.to_json() if isinstance(fit, econ.ExhibitFit) else json.dumps(fit, allow_nan=False)
    assert json.loads(econ.schema.validate(f"{schema}_fit.schema.json", document)) == []
    with pytest.raises(ValueError, match="unknown_setting"):
        run({"unknown_setting": True})
    with pytest.raises(TypeError):
        run([spec])


def test_typed_columns_preserve_missing_values_and_requested_order() -> None:
    """Source order is Q3, Q1, Q2. Presentation order is independent of dictionary order."""
    prepared = econ.prepare_sample({
        "rows": [
            {"id": "q3", "entity": "a", "period": 3, "period_end": 30, "available": 31},
            {"id": "q1", "entity": "a", "period": 1, "period_end": 10, "available": 11, "label": "First"},
            {"id": "q2", "entity": "a", "period": 2, "period_end": 20, "available": 21},
        ],
        "columns": {
            "units": {"unit": "orders", "values": {"integer": [3, 1, 2]}},
            "amount": {"unit": "USD", "values": {"float": [9.5, 3.0, 0.0]}, "present": [True, True, False]},
            "open": {"unit": "flag", "values": {"boolean": [None, True, False]}, "rename": "trading"},
        },
        "select": ["open", "units", "amount"],
        "peers": ["a"],
        "origin": 3,
        "as_of": 31,
        "data_cutoff": 30,
        "frequency": 4,
        "common_sample": True,
    })
    assert prepared["calendar"]["sample"]["source_rows"] == [1, 2, 0]
    assert prepared["calendar"]["sample"]["names"] == ["trading", "units", "amount"]
    assert prepared["calendar"]["sample"]["units"] == ["flag", "orders", "USD"]
    assert prepared["labels"] == ["First", None, None]
    assert prepared["matrix"] == [[1.0, 1.0, 3.0], [0.0, 2.0, None], [None, 3.0, 9.5]]
    assert prepared["retained"] == [0]
    assert prepared["dense"] == [[1.0, 1.0, 3.0]]
    table = econ.prepared_table(prepared)
    assert table.num_rows == 3
    assert table.column_names() == [
        "id",
        "entity",
        "period",
        "period_end",
        "available",
        "revision",
        "source_row",
        "label",
        "trading",
        "units",
        "amount",
    ]
    with pytest.raises(ValueError, match="invalid prepared"):
        econ.prepared_table({**prepared, "matrix": []})


def test_constant_price_growth_round_trip() -> None:
    """The two consecutive 10% growth intervals have zero change in growth."""
    fit = econ.prepare_sample(_example("preparation"))
    assert fit["balanced"] is True
    assert fit["matrix"] == [[None], [None], [0.0]]
    assert fit["paths"][0]["anchors"] == [100.0, 110.0]
    assert fit["paths"][0]["first"] == 3
    restored = econ.restore_sample({"paths": fit["paths"]})
    assert restored["paths"][0]["periods"] == [3]
    assert restored["paths"][0]["levels"] == pytest.approx([121.0], abs=1e-11)
    with pytest.raises(ValueError, match="restoration path"):
        econ.restore_sample({"paths": []})


def test_prepared_pyarrow_preserves_null_positions_and_identifiers() -> None:
    pa = pytest.importorskip("pyarrow")
    table = econ.prepared_table(econ.prepare_sample(_example("preparation"))).to_pyarrow()
    assert isinstance(table, pa.Table)
    assert table.column("id").to_pylist() == ["x1", "x2", "x3"]
    assert table.column("source_row").to_pylist() == [1, 2, 0]
    assert table.column("price").to_pylist() == [None, None, 0.0]


def test_preparation_rejects_unaligned_or_implicitly_masked_columns() -> None:
    spec = _example("preparation")
    spec["columns"]["price"]["values"] = {"integer": [121, 100]}
    with pytest.raises(ValueError, match="column length"):
        econ.prepare_sample(spec)
    spec["columns"]["price"]["values"] = {"float": np.ma.array([121.0, 100.0, 110.0], mask=[False, True, False])}
    with pytest.raises(ValueError, match="masked"):
        econ.prepare_sample(spec)


def test_diagonal_matrix_and_rank_deficient_identifying_equation() -> None:
    """Diagonal entries have singular values four and one and positive square roots two and one."""
    fit = econ.matrix_diagnostics(_example("matrix_diagnostics"))
    assert fit["rank"] == 2
    assert fit["condition"] == pytest.approx(4.0, abs=1e-12)
    assert fit["singular_values"] == pytest.approx([4.0, 1.0], abs=1e-12)
    assert fit["solution"] == pytest.approx([2.0, 3.0], abs=1e-12)
    assert fit["inverse"] is not None
    assert fit["cholesky"] is not None
    np.testing.assert_allclose(fit["inverse"], [[0.25, 0.0], [0.0, 1.0]], atol=1e-12, rtol=0)
    np.testing.assert_allclose(fit["cholesky"], [[2.0, 0.0], [0.0, 1.0]], atol=1e-12, rtol=0)
    with pytest.raises(ValueError, match="singular"):
        econ.matrix_diagnostics({"matrix": [[1, 1], [1, 1]], "rhs": [8, 3], "inverse": "pseudo"})


def test_binding_regression_coefficient_and_gaussian_moments() -> None:
    """The first group has mean three capped at one. The centered second group has mean zero."""
    fit = econ.bounded_regression(_example("bounded_regression"))
    assert fit["coefficients"] == pytest.approx([1.0, 0.0], abs=1e-7)
    assert fit["objective"] == pytest.approx(6.0, abs=1e-7)
    assert fit["gradient"] == pytest.approx([-4.0, 0.0], abs=1e-7)
    assert fit["projected_gradient"] == pytest.approx([0.0, 0.0], abs=1e-7)
    # Isserlis' theorem for a centered Gaussian with marginal variance four and covariance one.
    request = _example("expectation")
    moments = econ.expectation(request)
    assert moments["order"] == 7
    assert moments["nodes"] == 74
    assert moments["values"] == pytest.approx([1.0, 48.0], abs=1e-10)
    with pytest.raises(ValueError, match="unsupported order"):
        econ.expectation({**request, "order": 3})


def test_fixed_innovations_and_observation_mask() -> None:
    """OLS intercept one, slope one half and fixed regressor and residual coordinates."""
    spec = _example("generator")
    generated = econ.generate_sample(spec)
    assert generated["innovations"] == [[2.0, 0.0], [-2.0, 1.0]]
    assert generated["values"] == [[2.0, 2.0], [1.0, -2.0]]
    masked = econ.generate_sample({**spec, "mask": [[True, False], [False, True]]})
    assert masked["values"] == [[2.0, None], [None, -2.0]]


def test_indexed_generator_preserves_full_seed_and_burn_in() -> None:
    """Independent NumPy PCG64 controls from econ/tests/golden/generators.md."""
    result = econ.generate_sample({
        "design": {"family": "hac", "parameters": {"rho": 0.5}},
        "observations": 2,
        "burn_in": 1,
        "source": {"kind": "seeded", "seed": "18446744073709551615", "replicate": 1234567},
    })
    assert result["seed"] == "18446744073709551615"
    assert result["replicate"] == 1234567
    np.testing.assert_allclose(
        result["innovations"],
        [[-2.544124294232863], [-0.36245517382735193], [0.10599935216400727]],
        atol=1e-13,
        rtol=0,
    )


def test_pinned_synthetic_world_table_and_integrity_failure() -> None:
    spec = _example("dataset")
    result = econ.dataset(spec)
    assert result["data"] is not None
    assert result["data"]["synthetic"] is True
    assert result["data"]["reference_match"] is False
    assert result["data"]["sha256"] == "23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574"
    assert result["data"]["values"] == [[3, 1, 6, 5, 10, 8, 1], [2, 4, 4, 5, 10, 6, 2]]
    spec["file"]["sha256"] = "0000000000000000000000000000000000000000000000000000000000000000"
    with pytest.raises(ValueError, match="SHA-256"):
        econ.dataset(spec)


def test_report_preserves_unrounded_estimates_and_local_term_order() -> None:
    """Symmetric design with OLS intercept two and slope 1.3, evaluated at three."""
    request = _example("report")
    fit = econ.report(request)
    assert fit["terms"] == ["x", "intercept"]
    assert fit["coefficients"][0]["estimate"] == pytest.approx(1.3, abs=1e-12)
    assert fit["predictions"][0]["estimate"] == pytest.approx(5.9, abs=1e-10)
    assert fit["level"] == 0.9
    override = econ.report({**request, "scope": {"level": 0.95, "terms": ["intercept", "x"]}})
    assert override["level"] == 0.95
    assert override["terms"] == ["intercept", "x"]
    assert override["coefficients"][0]["estimate"] == pytest.approx(2.0, abs=1e-12)
    with pytest.raises(ValueError, match="term order"):
        econ.report({**request, "scope": {"terms": ["x"]}})


def test_report_tables_preserve_equation_and_step_axes() -> None:
    fit = econ.report(_example("report"))
    terms = econ.report_table(fit).to_pandas()
    assert terms.columns.tolist() == [
        "equation",
        "term",
        "estimate",
        "std_error",
        "statistic",
        "p_value",
        "lower",
        "upper",
        "level",
        "band",
        "simultaneous",
    ]
    assert terms["equation"].tolist() == ["output", "output"]
    assert terms["term"].tolist() == ["x", "intercept"]
    assert terms["estimate"].tolist() == pytest.approx([1.3, 2.0], abs=1e-12)
    forecasts = econ.report_prediction_table(fit).to_pandas()
    assert forecasts.columns.tolist() == [
        "step",
        "equation",
        "estimate",
        "std_error",
        "lower",
        "upper",
        "level",
        "band",
        "simultaneous",
    ]
    assert forecasts["step"].tolist() == [1]
    assert forecasts["equation"].tolist() == ["output"]
    assert forecasts["estimate"].tolist() == pytest.approx([5.9], abs=1e-10)
    with pytest.raises(ValueError, match="coefficient per term"):
        econ.report_table({**fit, "coefficients": []})
    with pytest.raises(ValueError, match="forecast step or equation order"):
        econ.report_prediction_table({**fit, "equations": ["different"]})


def test_resolved_reference_and_unknown_publication() -> None:
    references = econ.citations(_example("citation"))
    assert references["keys"] == ["kpss1992"]
    assert references["unknown"] == ["missing"]
    assert references["entries"][0]["doi"] == "10.1016/0304-4076(92)90104-Y"
    assert "Kwiatkowski" in references["text"]


def test_study_archive_directory_and_selective_regression_read() -> None:
    archive = econ.study_archive(_example("study_archive"))
    assert archive["keys"] == ["ols"]
    directory = econ.study_archive({"read": {"bytes": archive["bytes"], "keys": []}})
    assert directory["records"] == []
    selected = econ.study_archive({"read": {"bytes": archive["bytes"], "keys": ["ols"]}})
    result = selected["records"][0]["result"]
    assert "regression" in result
    regression = result["regression"]
    assert regression["fit"]["coefficients"] == pytest.approx([2.0, 1.3], abs=1e-10)
    assert regression["prediction"] is not None
    assert regression["prediction"]["mean"] == pytest.approx([5.9], abs=1e-10)
    with pytest.raises(ValueError, match="archive size"):
        econ.study_archive({"read": {"bytes": [1, 2, 3]}})


def test_typed_exhibit_preserves_gaps_and_revalidates_plot_ranges() -> None:
    fit = econ.exhibit(_example("exhibit"))
    assert isinstance(fit, econ.ExhibitFit)
    assert fit.title == "Demand <supply> & policy"
    assert fit.shared_x is True
    assert fit.shared_y is True
    prices, output = fit.panels
    assert prices["label"] == "Prices"
    assert output["label"] == "Output"
    assert output["x_range"] == [0, 3]
    assert output["y_range"] == [-3, 1.25]
    assert output["series"][0]["y"] == [-2, -1, None, 0.25]
    assert output["annotations"][0]["text"] == "Policy <A> & B"
    assert econ.ExhibitFit.from_json(fit.to_json()) == fit
    invalid = json.loads(fit.to_json())
    invalid["panels"][0]["x_range"] = [0, 1]
    with pytest.raises(ValueError, match="axis limits"):
        econ.ExhibitFit.from_json(json.dumps(invalid))
