"""Input-output controls from the Stage 11 worked examples and the independent io.R worksheet."""

from __future__ import annotations

import json
from pathlib import Path
from typing import TYPE_CHECKING

import numpy as np
import pytest

from finstack_quant import econ

if TYPE_CHECKING:
    from finstack_quant._wire import econ as wire

_REFERENCE = Path(__file__).parents[2] / "finstack-quant/econ/tests/golden/io.json"
_CSV = b"20,5,70,5\n20,0,10,20\n"
_DIGEST = "ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25"
_METADATA: wire.IoMetadata = {
    "source": "synthetic",
    "region": "World",
    "year": 2020,
    "unit": "USD",
    "valuation": "basic",
    "final_demand_label": "households",
    "primary_input_label": "value added",
}
_DOMAR = [0.9523809523809523, 0.47619047619047616]


@pytest.mark.parametrize(
    ("method", "schema"),
    [
        ("leontief", "io"),
        ("balance", "balance"),
        ("decompose", "decomposition"),
        ("regional", "regional"),
        ("footprint", "footprint"),
        ("value_chain", "value_chain"),
        ("sparse_io", "sparse_io"),
        ("read_io", "io_read"),
        ("io_catalogue", "io_catalogue"),
        ("network_equilibrium", "network"),
        ("incidence", "incidence"),
    ],
)
def test_io_schema_replay_and_invalid_options(method: str, schema: str) -> None:
    """Replay the documented inputs through the public wheel and validate the resulting wire shape."""
    run = getattr(econ, method)
    selector = f"{schema}_spec.schema.json"
    spec = json.loads(econ.schema.get(selector))["examples"][0]
    assert json.loads(econ.schema.validate(selector, json.dumps(spec, allow_nan=False))) == []
    fit = run(spec)
    payload = fit.to_json() if isinstance(fit, econ.DecompositionFit) else json.dumps(fit, allow_nan=False)
    assert json.loads(econ.schema.validate(f"{schema}_fit.schema.json", payload)) == []
    with pytest.raises(ValueError, match="unknown_setting"):
        run({**spec, "unknown_setting": True})
    with pytest.raises(TypeError):
        run([spec])


def test_household_multipliers_and_signed_balancing_match_independent_r_controls() -> None:
    reference = json.loads(_REFERENCE.read_text())["cases"][0]
    study = reference["io"]
    fit = econ.leontief(study["spec"])
    assert fit["closed"] is not None
    for actual, expected in [(fit["open"], study["open"]), (fit["closed"], study["closed"])]:
        assert actual["output"] == pytest.approx(expected["output"], abs=1e-12, rel=1e-12)
        assert actual["income"] == pytest.approx(expected["income"], abs=1e-12, rel=1e-12)
        assert actual["employment"] == pytest.approx(expected["employment"], abs=1e-12, rel=1e-12)
    for case in reference["balancing"]:
        result = econ.balance(case["spec"])
        assert result["method"] == case["spec"]["method"]
        np.testing.assert_allclose(result["transactions"], case["transactions"], atol=1e-12, rtol=1e-12)
        assert result["max_error"] <= case["spec"]["tolerance"]
    with pytest.raises(ValueError, match="Singular input-output system"):
        econ.leontief({"sectors": ["goods"], "transactions": [[100]], "final_demand": [0]})
    with pytest.raises(ValueError, match="Household closure leaves no exogenous final demand"):
        econ.leontief({
            "sectors": ["goods"],
            "transactions": [[20]],
            "final_demand": [80],
            "income": [80],
            "household_consumption": [80],
        })
    with pytest.raises(ValueError, match="row and column totals"):
        econ.balance({
            "sectors": ["A", "B"],
            "transactions": [[1, 1], [1, 1]],
            "row_targets": [3, 7],
            "column_targets": [4, 5],
        })


def test_decomposition_aligns_labels_and_distinguishes_levels_from_ratios() -> None:
    fit = econ.decompose({
        "base": {"sectors": ["A", "B"], "transactions": [[20, 5], [20, 0]], "final_demand": [75, 30]},
        "current": {"sectors": ["B", "A"], "transactions": [[0, 22], [5.2, 22]], "final_demand": [30, 82.8]},
    })
    assert fit.sectors == ["A", "B"]
    assert fit.change == pytest.approx([10, 2], abs=1e-12)
    assert fit.technology == pytest.approx([0, 0], abs=1e-12)
    assert fit.final_demand == pytest.approx([10, 2], abs=1e-12)
    assert fit.residual == pytest.approx([0, 0], abs=1e-12)
    base: wire.IoSpec = {"sectors": ["A"], "transactions": [[20]], "final_demand": [80]}
    ratio = econ.decompose({
        "base": base,
        "current": {"sectors": ["A"], "transactions": [[100]], "final_demand": [100]},
        "method": "multiplicative",
    })
    assert ratio.change == pytest.approx([2], abs=1e-12)
    assert ratio.technology == pytest.approx([1.6], abs=1e-12)
    assert ratio.final_demand == pytest.approx([1.25], abs=1e-12)
    with pytest.raises(ValueError, match="positive output"):
        econ.decompose({
            "base": {"sectors": ["A", "B"], "transactions": [[0, 0], [0, 0]], "final_demand": [10, 20]},
            "current": {"sectors": ["A", "B"], "transactions": [[0, 0], [0, 0]], "final_demand": [0, 20]},
            "method": "multiplicative",
        })


def _reader() -> wire.IoReadSpec:
    return {
        "bytes": list(_CSV),
        "sha256": _DIGEST,
        "format": "csv",
        "layout": "generic",
        "sectors": [{"region": "A", "industry": "goods"}, {"region": "B", "industry": "services"}],
        "uses": [{"region": "A", "category": "households"}, {"region": "B", "category": "households"}],
        "metadata": _METADATA,
    }


def test_csv_to_national_accounts_trade_and_household_emissions() -> None:
    read = econ.read_io(_reader())
    assert read["sha256"] == _DIGEST
    assert read["sales_rounding"] == [0, 0]
    assert read["purchase_rounding"] == [0, 0]
    assert read["table"]["output"] == [100, 50]
    assert read["table"]["value_added"] == [60, 45]
    assert read["national"]["sectors"] == ["A/goods", "B/services"]
    fit = econ.leontief({
        **read["national"],
        "named_demand_shock": {"A/goods": 7.8},
        "cost_shock": [0.07, 0],
        "tax_shock": [0.008, 0],
    })
    assert fit["output_change"] == pytest.approx([10, 2], abs=1e-12)
    assert fit["value_added_change"] == pytest.approx([6, 1.8], abs=1e-12)
    assert fit["leontief_price_change"] == pytest.approx([0.10, 0.01], abs=1e-12)
    assert fit["ghosh_price_change"] == pytest.approx([0.10, 0.04], abs=1e-12)
    assert fit["ghosh_value_change"] == pytest.approx([10, 0.5], abs=1e-12)
    assert fit["network"]["domar_weights"] == pytest.approx(_DOMAR, abs=1e-12)
    assert fit["network"]["downstreamness"] == pytest.approx([1.5384615384615385, 1.1538461538461537], abs=1e-12)
    regions = econ.regional({"table": read["table"]})
    assert regions["regions"] == ["A", "B"]
    assert regions["trade"] == [[0, 10], [30, 0]]
    assert regions["exports"] == [10, 30]
    assert regions["imports"] == [30, 10]
    extracted = econ.regional({
        "table": read["table"],
        "extraction": {"regions": ["A"], "mode": "complete", "share": 1},
    })["accounts"]["extraction"]
    assert extracted is not None
    assert extracted["sector_loss"] == pytest.approx([100, 20], abs=1e-12)
    assert extracted["total_loss"] == pytest.approx(120, abs=1e-12)
    study: wire.FootprintSpec = {
        "table": read["table"],
        "satellites": [{"name": "emissions", "unit": "t CO2", "production": [10, 10], "direct": [1, 1]}],
        "demand_shock": [[7.8, 0], [0, 0]],
    }
    emissions = econ.footprint(study)["accounts"][0]
    assert emissions["unit"] == "t CO2"
    assert emissions["intensities"] == pytest.approx([0.1, 0.2], abs=1e-12)
    assert emissions["multipliers"] == pytest.approx([0.1794871794871795, 0.21794871794871795], abs=1e-12)
    assert emissions["territorial"] == [11, 11]
    assert emissions["consumption_total"] == pytest.approx(22, abs=1e-12)
    assert emissions["impact"] == pytest.approx(1.4, abs=1e-12)
    # A alone gains 10% productivity. Independent R controls in 2026-12-29-production.md.
    network: wire.NetworkSpec = {"table": read["national"], "productivity": [0.09531017980432493, 0]}
    prices = econ.network_equilibrium(network)
    assert prices["real_gdp"] == pytest.approx(114.97698178886147, abs=1e-8)
    assert prices["prices"] == pytest.approx([0.8849779600251736, 0.9878550981110708], abs=1e-10)
    effect = econ.incidence({"network": network, "scales": [0, 1], "full": False, "step": 0.001})
    assert effect["exact"] == pytest.approx(0.09077159981364279, abs=1e-10)
    assert effect["linear"] == pytest.approx(0.09077159981364279, abs=1e-10)
    assert effect["output_gap"] == pytest.approx(0, abs=1e-10)
    merged = econ.regional({
        "table": read["table"],
        "region_map": {"A": "World", "B": "World"},
        "industry_map": {"services": "goods"},
    })
    assert merged["trade"] == [[0]]
    assert merged["accounts"]["value_added"] == [105]
    assert merged["accounts"]["technical"][0] == pytest.approx([0.3], abs=1e-12)
    global_fit = econ.footprint({
        **study,
        "region_map": {"A": "World", "B": "World"},
        "industry_map": {"services": "goods"},
    })
    assert global_fit["accounts"][0]["consumption_total"] == pytest.approx(22, abs=1e-12)
    change = econ.footprint({
        **study,
        "current": {
            "table": {**read["table"], "metadata": {**_METADATA, "year": 2021}},
            "satellites": [{"name": "emissions", "unit": "t CO2", "production": [5, 10], "direct": [1, 2]}],
        },
    })["accounts"][0]["change"]
    assert change is not None
    assert change["factors"] == ["intensity", "technology", "final_demand"]
    assert change["totals"] == pytest.approx([-5, 0, 0], abs=1e-12)
    assert change["direct"] == [0, 1]
    assert change["residual"] == pytest.approx([0, 0], abs=1e-12)
    with pytest.raises(ValueError, match="demand shock"):
        econ.footprint({**study, "demand_shock": [[1]]})
    with pytest.raises(ValueError, match="regional map"):
        econ.regional({"table": read["table"], "region_map": {"unknown": "World"}})


@pytest.mark.parametrize("variant", ["zip", "xls", "xlsx", "tsv", "text"])
def test_alternate_file_formats_reach_both_accounting_solvers(variant: str) -> None:
    spec = _reader()
    if variant == "tsv":
        spec["format"] = "tsv"
        spec["bytes"] = list(b"20\t5\t70\t5\n20\t0\t10\t20\n")
        spec["sha256"] = "24a21830fe9a8990d91cf6640a95b975b5f6da9dbca5b8b688daba2ccd46cd15"
    elif variant == "text":
        spec["format"] = "text"
        spec["bytes"] = list(b"20 5 70 5\n20 0 10 20\n")
        spec["sha256"] = "354ba0d4bade9877a30ed0362defb6ebf8e170179a54d49f149efc726f97c7d3"
    else:
        spec["bytes"] = list((_REFERENCE.parent / f"io_reader.{variant}").read_bytes())
        if variant == "zip":
            spec["sha256"] = "394d9294a648c0dbc7ad12b7633ba2f8788e7e62663a968e7fd38309c164591d"
            spec["member"] = "2020.csv"
        elif variant == "xls":
            spec["sha256"] = "44538fa5d21b23eb62fa142f1783b7511649841d4514988ffde35b1c6c1aea46"
            spec["format"] = "xls"
            spec["sheet"] = {"kind": "index", "value": 1}
        else:
            spec["sha256"] = "6fe840d72561e825384b7232d5d4d93cc605705eb34addea08870b07ec9844d9"
            spec["format"] = "xlsx"
            spec["sheet"] = {"kind": "name", "value": "Data"}
    read = econ.read_io(spec)
    assert read["sha256"] == spec["sha256"]
    assert read["table"]["transactions"] == [[20, 5], [20, 0]]
    assert read["table"]["demand"] == [[70, 5], [10, 20]]
    assert econ.regional({"table": read["table"]})["trade"] == [[0, 10], [30, 0]]
    fit = econ.leontief({**read["national"], "demand_shock": [7.8, 0]})
    assert fit["output_change"] == pytest.approx([10, 2], abs=1e-12)


def test_verified_manifest_reuse_and_digest_errors() -> None:
    request: wire.IoCatalogueSpec = {
        "provider": "oecd_icio",
        "release": "2023",
        "year": 2020,
        "files": [
            {"name": "control.csv", "bytes": list(_CSV), "sha256": _DIGEST, "source": "synthetic", "licence": "CC0"}
        ],
        "cache": [],
        "replace": False,
    }
    result = econ.io_catalogue(request)
    assert result["reused"] == []
    assert result["releases"][0]["last_year"] == 2020
    assert result["manifest"][0]["sha256"] == _DIGEST
    assert result["manifest"][0]["licence"] == "CC0"
    assert econ.io_catalogue({**request, "cache": result["manifest"]})["reused"] == ["control.csv"]
    with pytest.raises(ValueError, match="release covers"):
        econ.io_catalogue({**request, "year": 2022})
    with pytest.raises(ValueError, match="SHA-256"):
        econ.read_io({**_reader(), "sha256": "0000000000000000000000000000000000000000000000000000000000000000"})
    archive: wire.IoReadSpec = {
        **_reader(),
        "bytes": list((_REFERENCE.parent / "io_reader.zip").read_bytes()),
        "sha256": "394d9294a648c0dbc7ad12b7633ba2f8788e7e62663a968e7fd38309c164591d",
        "member": "../2020.csv",
    }
    with pytest.raises(ValueError, match="selected member missing"):
        econ.read_io(archive)


def test_inspection_preserves_signed_flows_and_negative_derived_value_added() -> None:
    spec = _reader()
    spec["bytes"] = list(b"-2,5,0,0\n6,0,0,0\n")
    with pytest.raises(ValueError, match="SHA-256"):
        econ.inspect_io(spec)
    spec["sha256"] = None
    report = econ.inspect_io(spec)
    assert report["table"]["transactions"] == [[-2, 5], [6, 0]]
    assert report["table"]["output"] == [3, 6]
    assert report["table"]["value_added"] == [-1, 1]
    assert report["purchase_output"] is None
    assert "national" not in report
    assert json.loads(econ.schema.validate("io_inspection.schema.json", json.dumps(report, allow_nan=False))) == []
    with pytest.raises(ValueError, match="nonnegative"):
        econ.read_io(spec)
    with pytest.raises(ValueError, match="invalid number"):
        econ.inspect_io({**spec, "bytes": list(b"NaN,5,0,0\n6,0,0,0\n")})


def test_inspection_distinguishes_output_reports_before_fixed_account_repair() -> None:
    # The two published output margins disagree. Preserve both and explicitly
    # choose the sales column for the Stage 11.2 four-unit-cell RAS control.
    request: wire.IoReadSpec = {
        "bytes": list(
            b",CAN_A,USA_B,CAN_HFCE,USA_HFCE,OUT\n"
            b"CAN_A,1,1,7,0,10\n"
            b"USA_B,1,1,0,13,20\n"
            b"VALU,6,14,0,0,20\n"
            b"OUT,11,19,7,13,30\n"
        ),
        "format": "csv",
        "layout": {"oecd_icio": {"release": 2023, "merge_subdivisions": False}},
        "metadata": _METADATA,
    }
    report = econ.inspect_io(request)
    assert report["table"]["output"] == [10, 20]
    assert report["purchase_output"] == [11, 19]
    assert report["sales_rounding"] == [1, 5]
    assert report["purchase_rounding"] == [3, 3]
    with pytest.raises(ValueError, match="Unbalanced sector"):
        econ.read_io(request)
    with pytest.raises(ValueError, match="original subdivisions"):
        econ.inspect_io({**request, "layout": {"oecd_icio": {"release": 2023, "merge_subdivisions": True}}})
    with pytest.raises(ValueError, match="unsupported edition or reference year"):
        econ.inspect_io({**request, "metadata": {**_METADATA, "year": 2022}})
    result = econ.balance({
        "sectors": ["CAN/A", "USA/B"],
        "transactions": report["table"]["transactions"],
        "accounts": {"output": [10, 20], "final_demand": [7, 13], "value_added": [6, 14]},
    })
    table = result["table"]
    assert table is not None
    np.testing.assert_allclose(table["transactions"], [[1.2, 1.8], [2.8, 4.2]], atol=1e-12, rtol=0)
    assert table["named_demand_shock"] is None
    assert table["fixed_output_change"] is None
    assert econ.leontief(table)["output"] == pytest.approx([10, 20], abs=1e-12)
    margins = econ.balance({"sectors": ["A"], "transactions": [[1]], "row_targets": [2], "column_targets": [2]})
    assert margins["table"] is None


def test_component_origin_and_zero_export_shares() -> None:
    spec: wire.ValueChainSpec = json.loads(econ.schema.get("value_chain_spec.schema.json"))["examples"][0]
    assembly = econ.value_chain(spec)
    assert assembly["exporter"] == "B"
    assert assembly["gross_exports"] == 10
    assert assembly["world_exports"] == 14
    assert assembly["vs_share"] == pytest.approx(0.4, abs=1e-12)
    assert assembly["terms"] == pytest.approx([6, 0, 0, 0, 0, 0, 4, 0, 0], abs=1e-12)
    assert assembly["by_sector"][0]["fva"] == pytest.approx(4, abs=1e-12)
    parts = econ.value_chain({**spec, "exporter": "A"})
    assert parts["vs1"] == pytest.approx(4, abs=1e-12)
    services = econ.value_chain({**spec, "exporter": "C"})
    assert services["gross_exports"] == 0
    assert services["vs_share"] is None
    assert services["vax_ratio"] is None
    with pytest.raises(ValueError, match="exporting region"):
        econ.value_chain({**spec, "exporter": "unknown"})


def test_sparse_selected_columns_transpose_and_group_totals() -> None:
    spec: wire.SparseIoSpec = json.loads(econ.schema.get("sparse_io_spec.schema.json"))["examples"][0]
    demand = econ.sparse_io(spec)
    assert demand["columns"] == [0]
    assert demand["values"][0] == pytest.approx([1.282051282051282, 0.2564102564102564], abs=1e-12)
    assert demand["totals"][0] == pytest.approx([1.5384615384615385], abs=1e-12)
    assert demand["residuals"] == pytest.approx([0], abs=1e-12)
    dual = econ.sparse_io({**spec, "transpose": True})
    assert dual["values"][0] == pytest.approx([1.282051282051282, 0.1282051282051282], abs=1e-12)
    grouped = econ.sparse_io({**spec, "columns": [1, 0], "groups": ["World", "World"], "aggregate_only": True})
    assert grouped["values"] == []
    assert grouped["groups"] == ["World"]
    np.testing.assert_allclose(grouped["totals"], [[1.1538461538461537], [1.5384615384615385]], atol=1e-12, rtol=0)
    with pytest.raises(ValueError, match="out-of-range column"):
        econ.sparse_io({**spec, "columns": [2]})


@pytest.mark.parametrize("solver", ["newton", "fixed_point"])
def test_csv_to_competitive_productivity_counterfactual(solver: wire.NetworkSolver) -> None:
    # Fixed Cobb-Douglas controls. The price dual gives log price changes of -0.10 and -0.01.
    read = econ.read_io(_reader())
    network: wire.NetworkSpec = {
        "table": read["national"],
        "solver": solver,
        "productivity": [0.078, 0],
        "tolerance": 1e-13,
    }
    result = econ.network_equilibrium(network)
    assert result["prices"] == pytest.approx([0.9048374180359595, 0.9900498337491681], abs=1e-11)
    assert result["quantities"] == pytest.approx([110.51709180756477, 50.502508354208395], abs=1e-9)
    assert result["nominal_gdp"] == pytest.approx(105, abs=1e-10)
    assert result["real_gdp"] == pytest.approx(113.09702339659383, abs=1e-9)
    assert result["wages"] == pytest.approx([1], abs=1e-11)
    assert result["profits"] == pytest.approx([0, 0], abs=1e-11)
    scenario: wire.IncidenceSpec = {"network": network, "scales": [0, 0.5, 1], "step": 0.001, "full": False}
    response = econ.incidence(scenario)
    assert response["revenue_domar"] == pytest.approx(_DOMAR, abs=1e-11)
    assert response["cost_domar"] == pytest.approx(_DOMAR, abs=1e-11)
    assert response["goods_incidence"] == pytest.approx([-0.10, -0.01], abs=1e-11)
    assert response["linear"] == pytest.approx(0.07428571428571429, abs=1e-11)
    assert response["exact"] == pytest.approx(0.07428571428571429, abs=1e-11)
    assert response["curvature"] == pytest.approx(0, abs=1e-11)
    assert response["output_gap"] == pytest.approx(0, abs=1e-11)
    assert response["harberger"] == pytest.approx(0, abs=1e-11)
    assert response["full_hessian"] is None
    assert response["curves"][1]["exact"] == pytest.approx(0.037142857142857144, abs=1e-11)
    with pytest.raises(ValueError, match="markups"):
        econ.network_equilibrium({**network, "markups": [0.5, 1]})
    with pytest.raises(ValueError, match="step"):
        econ.incidence({**scenario, "step": 0})


def test_large_sparse_table_serves_selected_columns_and_rejects_the_full_inverse() -> None:
    # The first block is the two-industry example. All remaining sectors are independent.
    spec: wire.SparseIoSpec = json.loads(econ.schema.get("sparse_io_spec.schema.json"))["examples"][0]
    spec["sectors"] = [f"sector_{index}" for index in range(8001)]
    spec["columns"] = [0, 8000]
    spec["block_size"] = 2
    selected = econ.sparse_io(spec)
    assert selected["columns"] == [0, 8000]
    assert selected["factor_nonzeros"] == 8003
    assert selected["values"][0][:2] == pytest.approx([1.282051282051282, 0.2564102564102564], abs=1e-12)
    assert selected["values"][1][8000] == 1
    grouped = econ.sparse_io({**spec, "columns": None, "aggregate_only": True, "transpose": True})
    assert grouped["dual_aggregation"]
    assert grouped["totals"][0] == pytest.approx([1.4102564102564104], abs=1e-12)
    assert grouped["totals"][8000] == [1]
    with pytest.raises(ValueError, match="workspace"):
        econ.sparse_io({**spec, "columns": None})


def test_one_sector_productivity_and_failed_clearing() -> None:
    spec: wire.NetworkSpec = json.loads(econ.schema.get("network_spec.schema.json"))["examples"][0]
    result = econ.network_equilibrium(spec)
    assert result["prices"] == pytest.approx([0.9090909090909091], abs=1e-12)
    assert result["quantities"] == pytest.approx([110], abs=1e-10)
    assert result["real_gdp"] == pytest.approx(110, abs=1e-10)
    with pytest.raises(RuntimeError, match="CES clearing failed"):
        econ.network_equilibrium({**spec, "solver": "fixed_point", "max_iterations": 1})
    fit = econ.incidence({"network": spec, "scales": [0, 1], "full": True, "step": 0.001})
    assert fit["linear"] == pytest.approx(0.09531017980432493, abs=1e-12)
    assert fit["exact"] == pytest.approx(0.09531017980432493, abs=1e-12)
    assert fit["full_hessian"] is not None
    assert fit["full_hessian"][0][0] == pytest.approx(0, abs=1e-12)


def test_workbook_zero_substitution_reports_absolute_coordinates() -> None:
    spec: wire.IoReadSpec = {
        "bytes": list((_REFERENCE.parent / "io_reader.xlsx").read_bytes()),
        "format": "xlsx",
        "sheet": {"kind": "name", "value": "Notes"},
        "layout": "generic",
        "sectors": [{"region": "A", "industry": "goods"}],
        "uses": [{"region": "A", "category": "households"}],
        "metadata": _METADATA,
    }
    with pytest.raises(ValueError, match="row 4, column 3"):
        econ.read_io(spec)
    read = econ.read_io({**spec, "zero_non_numeric": True})
    assert read["replacements"] == [{"row": 4, "column": 3, "original": "missing"}]
    assert read["table"]["transactions"] == [[0]]
    assert read["table"]["value_added"] == [2]


def test_returning_value_and_repeated_border_crossings() -> None:
    # Dense independent R reference from reference/value_chain.md, including both double-counting terms.
    result = econ.value_chain({
        "table": {
            "sectors": [
                {"region": "A", "industry": "Parts"},
                {"region": "B", "industry": "Assembly"},
                {"region": "A", "industry": "Services"},
                {"region": "C", "industry": "Ore"},
            ],
            "uses": [
                {"region": "C", "category": "Final"},
                {"region": "A", "category": "Household"},
                {"region": "B", "category": "Final"},
                {"region": "A", "category": "Capital"},
            ],
            "transactions": [[2, 3, 1, 2], [4, 1, 2, 1], [1, 2, 2, 1], [2, 1, 1, 3]],
            "demand": [[1, 8, 2, 3], [2, 2, 13, 1], [2, 6, 4, 2], [9, 3, 2, 1]],
            "metadata": _METADATA,
        },
        "exporter": "A",
    })
    assert result["world_exports"] == 39
    assert result["gross_exports"] == 17
    assert result["vs"] == pytest.approx(3.5047824229704885, abs=1e-12)
    assert result["vs1"] == pytest.approx(3.2401488277646737, abs=1e-12)
    assert result["terms"] == pytest.approx(
        [
            7.27598759355905,
            3.27084919735775,
            0.5835360833039268,
            1.0058379609853338,
            0.7356554600585619,
            0.6233512817648877,
            1.7240124064409488,
            0.8944551263566491,
            0.8863148901728908,
        ],
        abs=1e-12,
    )


@pytest.mark.parametrize("release", [2016, 2018, 2021, 2023])
def test_icio_reorders_suppliers_and_merges_both_country_subdivisions(release: int) -> None:
    # Synthetic labelled header and independent margins shared with macro_econ/providers.rs.
    data = (
        b",CN1_A,CN2_A,MX1_B,MX2_B,CN1_HFCE,CN2_HFCE,MX1_HFCE,MX2_HFCE,OUT\n"
        b"MX1_B,5,5,0,0,2,3,5,5,25\n"
        b"CN1_A,5,5,2,1,20,20,2,1,56\n"
        b"MX2_B,5,5,0,0,2,3,5,5,25\n"
        b"CN2_A,5,5,1,1,15,15,1,1,44\n"
        b"VALU,36,24,22,23,0,0,0,0,105\n"
        b"OUT,56,44,25,25,39,41,13,12,150\n"
    )
    result = econ.read_io({
        "bytes": list(data),
        "format": "csv",
        "layout": {"oecd_icio": {"release": release, "merge_subdivisions": True}},
        "metadata": {**_METADATA, "year": 2010},
    })
    assert result["national"]["sectors"] == ["CHN/A", "MEX/B"]
    assert result["table"]["transactions"] == [[20, 5], [20, 0]]
    assert result["table"]["demand"] == [[70, 5], [10, 20]]
    assert econ.regional({"table": result["table"]})["trade"] == [[0, 10], [30, 0]]


def test_wiod_normalizes_region_codes_before_bilateral_trade() -> None:
    data = (
        b"2011,,,,ROU,USA,ROM,USA,TOT\n"
        b",,,,1,1,37,37,GO\n"
        b"AtB,Farming,USA,1,20,0,10,20,50\n"
        b"AtB,Farming,ROM,1,20,5,70,5,100\n"
        b"VA,Value added,,,60,45,0,0,105\n"
        b"GO,Gross output,,,100,50,80,25,150\n"
    )
    spec: wire.IoReadSpec = {
        "bytes": list(data),
        "format": "csv",
        "layout": "wiod2013",
        "metadata": {**_METADATA, "year": 2011},
    }
    read = econ.read_io(spec)
    assert read["national"]["sectors"] == ["ROU/AtB", "USA/AtB"]
    assert read["table"]["uses"][0] == {"region": "ROU", "category": "37"}
    assert econ.regional({"table": read["table"]})["trade"] == [[0, 10], [30, 0]]
    with pytest.raises(ValueError, match="year"):
        econ.read_io({**spec, "metadata": {**_METADATA, "year": 2010}})
