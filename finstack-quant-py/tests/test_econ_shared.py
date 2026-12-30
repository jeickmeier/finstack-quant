"""Public Python controls for the shared econometric workflows."""

from __future__ import annotations

import csv
from io import StringIO
import json
from typing import TYPE_CHECKING, Any, cast

import numpy as np
import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from finstack_quant._wire import econ as wire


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
        ("generate_batch", "generator_batch"),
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
    assert not json.loads(econ.schema.validate(f"{schema}_spec.schema.json", json.dumps(spec, allow_nan=False)))[
        "has_errors"
    ]
    fit = run(spec)
    document = fit.to_json() if isinstance(fit, econ.ExhibitFit | econ.ReportFit) else json.dumps(fit, allow_nan=False)
    assert not json.loads(econ.schema.validate(f"{schema}_fit.schema.json", document))["has_errors"]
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
    assert fit["lower_multipliers"] == pytest.approx([0.0, 0.0], abs=1e-7)
    assert fit["upper_multipliers"] == pytest.approx([4.0, 0.0], abs=1e-7)
    # Isserlis' theorem for a centered Gaussian with marginal variance four and covariance one.
    request = _example("expectation")
    moments = econ.expectation(request)
    assert moments["order"] == 7
    assert moments["nodes"] == 74
    assert moments["values"] == pytest.approx([1.0, 48.0], abs=1e-10)
    with pytest.raises(ValueError, match="unsupported order"):
        econ.expectation({**request, "order": 3})


@pytest.mark.parametrize("solver", ["newton", "trust_region"])
def test_bounded_positive_root_from_poor_start(solver: wire.SteadySolver) -> None:
    """Repeat the analytic x² = 4 comparison of the optional Julia solvers on both Quant solvers."""
    fit = econ.steady_state({
        "variables": [{"name": "x", "initial": 0.01, "lower": 0.0}],
        "equations": [{"label": "production", "residual": [{"current": "x"}, {"pow": 2}, {"constant": 4}, "sub"]}],
        "solver": solver,
    })
    assert fit["levels"] == pytest.approx([2.0], abs=3e-11)
    assert fit["residuals"] == pytest.approx([0.0], abs=1e-10)
    assert fit["current"] == pytest.approx([4.0], abs=6e-11)


@pytest.mark.parametrize("solver", ["newton", "trust_region"])
def test_stationary_point_with_nonzero_residual_is_not_an_equilibrium(solver: wire.SteadySolver) -> None:
    """The residual q squared plus one is stationary at zero and strictly positive everywhere."""
    with pytest.raises(RuntimeError, match="stationary non-root at clearing"):
        econ.steady_state({
            "variables": [{"name": "q", "initial": 0}],
            "equations": [
                {"label": "clearing", "residual": [{"current": "q"}, {"current": "q"}, "mul", {"constant": 1}, "add"]}
            ],
            "solver": solver,
        })


def test_active_set_distinguishes_floor_and_cap_and_enforces_iteration_budget() -> None:
    """At (0, 1) the score gradient (1, -5) is balanced by the two one-sided constraints."""
    spec: wire.BoundedRegressionSpec = {
        "x": [[1, 0], [0, 1], [1, 1]],
        "y": [-3, 4, 3],
        "names": ["floor", "cap"],
        "initial": [0.5, 0.5],
        "bounds": [{"lower": 0}, {"upper": 1}],
        "method": "active_set",
    }
    fit = econ.bounded_regression(spec)
    assert fit["coefficients"] == pytest.approx([0, 1], abs=1e-12)
    assert fit["gradient"] == pytest.approx([1, -5], abs=1e-12)
    assert fit["lower_multipliers"] == pytest.approx([1, 0], abs=1e-12)
    assert fit["upper_multipliers"] == pytest.approx([0, 5], abs=1e-12)
    assert fit["projected_gradient"] == pytest.approx([0, 0], abs=1e-12)
    assert fit["objective"] == pytest.approx(11, abs=1e-12)
    with pytest.raises(RuntimeError, match="iteration"):
        econ.bounded_regression({**spec, "max_iterations": 1})


def test_fixed_innovations_and_observation_mask() -> None:
    """OLS intercept one, slope one half and fixed regressor and residual coordinates."""
    spec = _example("generator")
    generated = econ.generate_sample(spec)
    assert generated["innovations"] == [[2.0, 0.0], [-2.0, 1.0]]
    assert generated["values"] == [[2.0, 2.0], [1.0, -2.0]]
    masked = econ.generate_sample({**spec, "mask": [[True, False], [False, True]]})
    assert masked["values"] == [[2.0, None], [None, -2.0]]


def test_indexed_generator_preserves_full_seed_and_burn_in() -> None:
    """Independent NumPy PCG64 controls from econ/tests/reference/generators.md."""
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


def test_generator_batch_keeps_absolute_streams_and_partial_chunks() -> None:
    """Use the independent PCG64 control in reference/generators.md with a final short chunk."""
    sample: wire.GeneratorSpec = {
        "design": {"family": "hac", "parameters": {"rho": 0.5}},
        "observations": 2,
        "burn_in": 1,
        "source": {"kind": "seeded", "seed": "18446744073709551615", "replicate": 1234567},
    }
    request: wire.GeneratorBatchSpec = {"sample": sample, "replications": 3, "chunk_size": 2}
    batch = econ.generate_batch(request)
    assert batch["seed"] == "18446744073709551615"
    assert batch["failed"] == 0
    assert [draw["replicate"] for draw in batch["outcomes"]] == [1234567, 1234568, 1234569]
    assert [draw["error"] for draw in batch["outcomes"]] == [None, None, None]
    first = batch["outcomes"][0]["sample"]
    assert first is not None
    np.testing.assert_allclose(
        first["innovations"],
        [[-2.544124294232863], [-0.36245517382735193], [0.10599935216400727]],
        atol=1e-13,
        rtol=0,
    )
    assert batch == econ.generate_batch({**request, "chunk_size": 1})
    assert batch == econ.generate_batch({**request, "chunk_size": 3})
    # Independent first coordinates for these streams are -2.5441, -1.0881 and 1.1189.
    # Only the first policy effect exceeds the representable range.
    stress: wire.GeneratorSpec = {
        "design": {"family": "policy_effects", "parameters": {"effects": [0.0], "std": 1e308, "correlation": 0.0}},
        "observations": 1,
        "source": sample["source"],
    }
    failed = econ.generate_batch({**request, "sample": stress})
    assert failed["failed"] == 1
    bad, second, third = failed["outcomes"]
    assert bad["replicate"] == 1234567
    assert bad["sample"] is None
    assert bad["error"]
    assert second["sample"] is not None
    assert third["sample"] is not None
    assert second["sample"]["innovations"][0][0] == pytest.approx(-1.0881197815209869, abs=1e-13)
    assert third["sample"]["innovations"][0][0] == pytest.approx(1.1188575611885438, abs=1e-13)
    assert failed == econ.generate_batch({**request, "sample": stress, "chunk_size": 1})
    with pytest.raises(ValueError, match="chunk size"):
        econ.generate_batch({**request, "chunk_size": 0})
    with pytest.raises(ValueError, match="seeded sample"):
        econ.generate_batch({**request, "sample": _example("generator")})
    with pytest.raises(ValueError, match="replicate index overflow"):
        econ.generate_batch({
            **request,
            "sample": {**sample, "source": {"kind": "seeded", "seed": "1", "replicate": 4294967295}},
        })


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
    assert fit.terms == ["x", "intercept"]
    assert fit.coefficients[0]["estimate"] == pytest.approx(1.3, abs=1e-12)
    assert fit.predictions[0]["estimate"] == pytest.approx(5.9, abs=1e-10)
    assert fit.level == 0.9
    override = econ.report({**request, "scope": {"level": 0.95, "terms": ["intercept", "x"]}})
    assert override.level == 0.95
    assert override.terms == ["intercept", "x"]
    assert override.coefficients[0]["estimate"] == pytest.approx(2.0, abs=1e-12)
    with pytest.raises(ValueError, match="term order"):
        econ.report({**request, "scope": {"terms": ["x"]}})


def test_poisson_report_and_exhibit_keep_the_exposure_scale() -> None:
    """Eight events over eight exposure units imply a zero log rate and two events per row."""
    spec: wire.CountSpec = {
        "model": "poisson",
        "names": [],
        "x": [[], [], [], []],
        "y": [0, 1, 2, 5],
        "exposure": [2, 2, 2, 2],
    }
    report = econ.report({"model": {"kind": "count", "spec": spec, "response": "claims", "robust": False}})
    assert report.level == 0.9
    assert report.coefficients[0]["estimate"] == pytest.approx(0, abs=1e-10)
    # Model-based inverse information is 1/8.
    assert report.coefficients[0]["std_error"] == pytest.approx(0.3535533905932738, abs=1e-10)
    chart = econ.exhibit({
        "title": "Expected claims",
        "source": "Poisson exposure control",
        "x_label": "Policy",
        "x_unit": "index",
        "data": {"count": econ.count_regression(spec)},
    })
    assert chart.panels[0]["series"][0]["y"] == pytest.approx([2, 2, 2, 2], abs=1e-10)


def test_quantile_report_and_exhibit_keep_the_cluster_bootstrap_intervals() -> None:
    """Independent order statistics and NumPy bootstrap controls in reference/2026-12-30-shared.md."""
    fit = econ.quantile(
        [[0], [1], [0], [1], [0], [1], [0], [1], [0], [1]],
        [0, 2, 1, 4, 2, 8, 3, 15, 4, 19],
        {
            "names": ["x"],
            "intercept": True,
            "quantiles": [0.25, 0.75],
            "bootstrap": {"seed": 11, "replications": 24, "level": 0.9, "clusters": [1, 1, 2, 2, 3, 3, 4, 4, 5, 5]},
        },
    )
    spec: wire.ReportSpec = {"model": {"kind": "quantile", "fit": fit, "response": "y", "predict": [0, 1]}}
    report = econ.report(spec)
    assert report.equations == ["y [q=0.25]", "y [q=0.75]"]
    terms = report.to_pandas()
    assert terms["term"].tolist() == ["intercept", "x", "intercept", "x"]
    assert terms["estimate"].tolist() == pytest.approx([1, 3, 3, 12], abs=1e-10)
    assert terms["lower"].tolist() == pytest.approx([0, 2, 1.15, 3.45], abs=1e-10)
    assert terms["upper"].tolist() == pytest.approx([3, 12, 4, 15], abs=1e-10)
    predictions = report.to_prediction_table().to_pandas()
    assert predictions["step"].tolist() == [1, 1, 2, 2]
    assert predictions["estimate"].tolist() == pytest.approx([1, 3, 4, 15], abs=1e-10)
    with pytest.raises(ValueError, match="stored bootstrap percentiles"):
        econ.report({**spec, "scope": {"level": 0.95}})
    chart = econ.exhibit({
        "title": "Conditional slopes",
        "source": "Cluster pairs",
        "x_label": "Quantile",
        "x_unit": "probability",
        "variables": ["x"],
        "level": 0.9,
        "data": {"quantile": {"fit": fit, "units": ["USD", "USD/year"]}},
    })
    slope = chart.panels[0]["series"][0]
    assert slope["x"] == [0.25, 0.75]
    assert slope["y"] == pytest.approx([3, 12], abs=1e-10)
    assert slope["band"] is not None
    assert slope["band"]["lower"] == pytest.approx([2, 3.45], abs=1e-10)
    assert slope["band"]["upper"] == pytest.approx([12, 15], abs=1e-10)


def test_report_tables_preserve_equation_and_step_axes() -> None:
    live = econ.report(_example("report"))
    assert isinstance(live, econ.ReportFit)
    fit = econ.ReportFit.from_json(live.to_json())
    assert fit == live
    assert fit.model == "linear"
    assert fit.terms == ["x", "intercept"]
    assert fit.equations == ["output"]
    assert fit.response == [0, 0, 2, 3, 5]
    assert fit.level == 0.9
    terms = fit.to_arrow().to_pandas()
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
    assert fit.to_polars()["term"].to_list() == ["x", "intercept"]
    forecasts = fit.to_prediction_table().to_pandas()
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
    saved = json.loads(fit.to_json())
    with pytest.raises(ValueError, match="response does not match retained sample axes"):
        econ.ReportFit.from_json(json.dumps({**saved, "response": [0]}))
    with pytest.raises(ValueError, match="duplicate retained row"):
        econ.ReportFit.from_json(json.dumps({**saved, "rows": [0, 0, 2, 3, 4]}))
    with pytest.raises(ValueError, match="coefficient per term"):
        econ.ReportFit.from_json(json.dumps({**saved, "coefficients": []}))
    with pytest.raises(ValueError, match="coefficient axes"):
        econ.ReportFit.from_json(json.dumps({**saved, "equations": ["different"]}))
    saved["predictions"][0]["equation"] = "different"
    with pytest.raises(ValueError, match="forecast step or equation order"):
        econ.ReportFit.from_json(json.dumps(saved))


def test_report_pyarrow_keeps_missing_coefficient_intervals() -> None:
    pa = pytest.importorskip("pyarrow")
    fit = econ.pca([[-1, -2], [0, 0], [1, 2]], {"names": ["a", "b"], "standardize": False, "components": 1})
    table = econ.report({"model": {"kind": "pca", "fit": fit}}).to_pyarrow()
    assert isinstance(table, pa.Table)
    assert table.column("equation").to_pylist() == ["a", "b"]
    assert table.column("term").to_pylist() == ["PC1", "PC1"]
    assert table.column("lower").to_pylist() == [None, None]
    assert table.column("upper").to_pylist() == [None, None]


def test_report_exports_escape_labels_and_keep_unrounded_csv_values() -> None:
    spec = _example("report")
    label = 'Output, "Q1"\n<sales> & fees_1'
    spec["model"]["response"] = label
    fit = econ.report({**spec, "scope": {"digits": 0}})
    assert str(fit) == fit.text
    assert "Predictions" in fit.text
    assert "&lt;sales&gt; &amp; fees_1" in fit.html
    assert r"\& fees\_1" in fit.latex
    coefficients = list(csv.DictReader(StringIO(fit.csv)))
    assert [row["equation"] for row in coefficients] == [label, label]
    assert [float(row["estimate"]) for row in coefficients] == pytest.approx([1.3, 2.0], abs=1e-12)
    (prediction,) = csv.DictReader(StringIO(fit.prediction_csv))
    assert prediction["equation"] == label
    assert float(prediction["estimate"]) == pytest.approx(5.9, abs=1e-10)


def test_restored_report_composes_with_matplotlib_axes() -> None:
    """A nested plot accessor must respect a caller's existing layout after reload."""
    from matplotlib.figure import Figure

    live = econ.report(_example("report"))
    restored = econ.ReportFit.from_json(live.to_json())
    figure = Figure()
    left, right = figure.subplots(1, 2)
    assert restored.plot.coefficients(ax=left) is left
    assert restored.plot.predictions(ax=right) is right
    assert figure.axes == [left, right]
    assert left.has_data()
    assert right.has_data()
    assert restored == live


def test_fixed_effects_report_retains_original_rows_after_singleton_removal() -> None:
    """The first two entities have within slopes three and one on the same centered design."""
    fit = econ.report({
        "model": {
            "kind": "fixed_effects",
            "spec": {
                "names": ["x"],
                "panel": {
                    "entities": [1, 1, 1, 2, 2, 2, 3],
                    "periods": [1, 2, 3, 1, 2, 3, 1],
                    "time_effects": False,
                },
                "covariance": "classical",
                "level": 0.95,
            },
            "x": [-1, 0, 1, -1, 0, 1, 8],
            "y": [1, 4, 7, 2, 2, 4, 100],
            "response": "y",
        }
    })
    assert fit.rows == [0, 1, 2, 3, 4, 5]
    assert fit.n_obs == 6
    assert fit.rank == fit.residual_df == 3
    assert fit.terms == ["x"]
    assert fit.coefficients[0]["estimate"] == pytest.approx(2, abs=1e-12)
    assert fit.fitted is not None
    assert fit.fitted[0] == pytest.approx(2, abs=1e-12)


def test_iv_report_preserves_structural_equation() -> None:
    """The binary instrument shifts the outcome mean by six and treatment mean by two."""
    fit = econ.report({
        "model": {
            "kind": "iv",
            "spec": {
                "controls": [],
                "instruments": ["z"],
                "treatment": "d",
                "intercept": True,
                "covariance": "classical",
                "level": 0.95,
            },
            "controls": [],
            "y": [-1, 7, 1, 5, 5, 13, 7, 11],
            "treatment": [0, 2, 0, 2, 2, 4, 2, 4],
            "instruments": [0, 0, 0, 0, 1, 1, 1, 1],
            "response": "outcome",
        }
    })
    assert fit.equations == ["outcome"]
    assert fit.terms == ["intercept", "d"]
    assert [row["estimate"] for row in fit.coefficients] == pytest.approx([0, 3], abs=1e-12)


def test_ardl_report_projects_driver_rows_in_period_order() -> None:
    """Errors [1, -1, 0, 0, -1, 1] about y = 1 + 2x are orthogonal to both columns."""
    fit = econ.report({
        "model": {
            "kind": "ardl",
            "spec": {"names": ["x"], "orders": [{"p": 0, "q": 0}]},
            "x": [0, 1, 2, 3, 4, 5],
            "y": [2, 2, 5, 7, 8, 12],
            "periods": [0, 1, 2, 3, 4, 5],
            "response": "y",
            "predict": {"history": [[5, 12]], "drivers": [[6, [6]], [7, [7]]], "end": 7},
        }
    })
    assert fit.terms == ["intercept", "x[t-0]"]
    assert [row["estimate"] for row in fit.coefficients] == pytest.approx([1, 2], abs=1e-12)
    assert [row["estimate"] for row in fit.predictions] == pytest.approx([13, 15], abs=1e-12)
    assert fit.prediction_band == "unavailable"


def test_sarima_report_keeps_seasonal_forecast_uncertainty() -> None:
    """A seasonal random walk repeats the last four levels, with two unit shocks at step five."""
    fit = econ.report({
        "model": {
            "kind": "sarima",
            "response": "y",
            "spec": {
                "y": [1, 2, 3, 4, 2, 3, 4, 5, 3, 4, 5, 6],
                "orders": [{"p": 0, "d": 0, "q": 0, "seasonal_p": 0, "seasonal_d": 1, "seasonal_q": 0}],
                "period": 4,
                "method": "exact",
                "term": "none",
                "search": "grid",
                "criterion": "bic",
                "horizon": 5,
                "level": 0.95,
                "fixed": {
                    "ar": [],
                    "ma": [],
                    "seasonal_ar": [],
                    "seasonal_ma": [],
                    "regression": [],
                    "constant": 0,
                    "variance": 1,
                },
            },
        }
    })
    assert fit.level == 0.95
    assert fit.prediction_band == "prediction"
    forecasts = fit.to_prediction_table().to_dict()
    assert forecasts["estimate"] == pytest.approx([3, 4, 5, 6, 3], abs=1e-12)
    assert forecasts["std_error"] == pytest.approx([1, 1, 1, 1, 1.4142135623730951], abs=1e-12)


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
    regression = cast("wire.StudyResultRegression", result)["regression"]
    assert isinstance(regression["fit"], dict)
    assert regression["fit"]["coefficients"] == pytest.approx([2.0, 1.3], abs=1e-10)
    assert regression["prediction"] is not None
    assert regression["prediction"]["mean"] == pytest.approx([5.9], abs=1e-10)
    with pytest.raises(ValueError, match="archive size"):
        econ.study_archive({"read": {"bytes": [1, 2, 3]}})


def test_selective_archive_replay_feeds_time_series_report_and_binary_exhibit() -> None:
    """The AR(1) lag cross product is one over sum of squares two. Binary group rates are 1/4 and 3/4."""
    packed = econ.study_archive({
        "pack": {
            "name": "forecast and choice",
            "compress": True,
            "entries": [
                {
                    "key": "choice",
                    "input": {
                        "logit": {
                            "x": [0, 0, 0, 0, 1, 1, 1, 1],
                            "y": [0, 0, 0, 1, 0, 1, 1, 1],
                            "spec": {"names": ["x"], "intercept": True},
                            "predict": [0, 1],
                        }
                    },
                },
                {
                    "key": "forecast",
                    "input": {
                        "arima": {
                            "spec": {"p": 1, "d": 0, "q": 0, "intercept": False, "select_p": False, "horizon": 2},
                            "y": [1, 1, 0, 0, 1],
                        }
                    },
                },
            ],
        },
    })
    read = econ.study_archive({"read": {"bytes": packed["bytes"], "keys": ["forecast", "choice"]}})
    forecast, choice = read["records"]
    assert "arima" in forecast["result"]
    arima = cast("wire.StudyResultArima", forecast["result"])["arima"]
    report = econ.report({"model": {"kind": "arima", "fit": arima, "response": "output"}})
    assert report.level == 0.68
    assert report.coefficients[0]["estimate"] == pytest.approx(0.5, abs=1e-12)
    assert report.predictions[0]["estimate"] == pytest.approx(0.5, abs=1e-12)
    assert report.predictions[1]["estimate"] == pytest.approx(0.25, abs=1e-12)
    assert "logit" in choice["result"]
    logit = cast("wire.StudyResultLogit", choice["result"])["logit"]
    assert logit["prediction"] == pytest.approx([0.25, 0.75], abs=1e-9)
    chart = econ.exhibit({
        "title": "Fitted participation",
        "source": "Two groups of four",
        "x_label": "Participant",
        "x_unit": "index",
        "data": {"logit": logit["fit"]},
    })
    series = chart.panels[0]["series"][0]
    assert series["x"] == [0, 1, 2, 3, 4, 5, 6, 7]
    assert series["y"] == pytest.approx([0.25, 0.25, 0.25, 0.25, 0.75, 0.75, 0.75, 0.75], abs=1e-9)


def test_difference_filter_exhibits_keep_undefined_phase_at_zero_frequency() -> None:
    """First differences remove a constant and double a signal alternating every period."""
    transfer = econ.transfer({"numerator": [1, -1], "ar": [], "variance": 2, "frequency": [0, 0.5]})
    response = econ.filter_response({"filter": {"hamilton_difference": {"horizon": 1}}, "frequency": [0, 0.5]})
    spec: wire.ExhibitSpec = {
        "title": "First difference",
        "source": "Analytical two-point response",
        "x_label": "Frequency",
        "x_unit": "cycles per observation",
        "variables": ["gain", "phase"],
        "data": {"filter_response": response},
    }
    source: wire.ExhibitData = {"transfer": {"fit": transfer, "gain_unit": "ratio", "density_unit": "power"}}
    for chart in (econ.exhibit(spec), econ.exhibit({**spec, "data": source})):
        gain, phase = chart.panels
        assert gain["series"][0]["x"] == [0, 0.5]
        assert gain["series"][0]["y"] == pytest.approx([0, 2], abs=2e-12)
        assert phase["series"][0]["y"][0] is None
        assert phase["series"][0]["y"][1] == pytest.approx(0, abs=2e-12)
    density = econ.exhibit({**spec, "data": source, "variables": ["density"]})
    assert density.panels[0]["series"][0]["y"] == pytest.approx([0, 8], abs=2e-12)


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
