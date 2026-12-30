"""Registry-backed schema discovery, retrieval and validation.

These three functions are the surface an agent uses to author a payload without
being handed a 158k-token union: list what exists, fetch the one schema that
matters, then get pointer-precise feedback on a near miss.
"""

from __future__ import annotations

import json
from pathlib import Path
from types import ModuleType

import pytest

from finstack_quant.analytics import schema as analytics_schema
from finstack_quant.attribution import schema as attribution_schema
from finstack_quant.calibration import schema as calibration_schema
from finstack_quant.cashflows import schema as cashflows_schema
from finstack_quant.core import schema as core_schema
from finstack_quant.covenants import schema as covenants_schema
from finstack_quant.econ import schema as econ_schema
from finstack_quant.margin import schema as margin_schema
from finstack_quant.models.factor import schema as factor_model_schema
from finstack_quant.portfolio import Portfolio, schema as portfolio_schema
from finstack_quant.scenarios import schema as scenarios_schema
from finstack_quant.statements import schema as statements_schema
from finstack_quant.valuations import schema as valuations_schema

ROOT = Path(__file__).resolve().parents[2]

# Crate directory (and artifact family, where a crate publishes several) behind
# each Python namespace. The models crate also publishes a `schemas/models`
# family that has no Python namespace yet; like the statements-analytics
# registry it is tracked as binding work.
NAMESPACE_CORPUS = {
    analytics_schema: ("analytics", "schemas/"),
    attribution_schema: ("attribution", "schemas/"),
    calibration_schema: ("calibration", "schemas/"),
    cashflows_schema: ("cashflows", "schemas/"),
    core_schema: ("core", "schemas/"),
    covenants_schema: ("covenants", "schemas/"),
    econ_schema: ("econ", "schemas/"),
    factor_model_schema: ("factor", "schemas/"),
    margin_schema: ("margin", "schemas/"),
    portfolio_schema: ("portfolio", "schemas/"),
    scenarios_schema: ("scenarios", "schemas/"),
    statements_schema: ("statements", "schemas/"),
    valuations_schema: ("valuations", "schemas/"),
}
NAMESPACES = list(NAMESPACE_CORPUS)


@pytest.mark.parametrize("namespace", NAMESPACES)
def test_index_describes_every_artifact(namespace: ModuleType) -> None:
    index = json.loads(namespace.index())

    assert index["schema_index_version"] == 1
    assert index["artifacts"], "every schema namespace publishes at least one artifact"
    for row in index["artifacts"]:
        assert set(row) == {"$id", "bytes", "kind", "path", "summary", "title", "type_name"}
        assert row["kind"] in {"input", "output", "component"}
        assert row["bytes"] > 0
        assert row["summary"]

    paths = [row["path"] for row in index["artifacts"]]
    assert paths == sorted(paths)
    crate, family = NAMESPACE_CORPUS[namespace]
    checked_in = json.loads((ROOT / "finstack-quant" / crate / "schemas" / "index.json").read_text())
    expected = {row["path"] for row in checked_in["artifacts"] if row["path"].startswith(family)}
    assert set(paths) == expected, "the namespace must serve exactly the crate's checked-in artifacts"


@pytest.mark.parametrize("namespace", NAMESPACES)
def test_get_accepts_path_id_and_filename(namespace: ModuleType) -> None:
    row = json.loads(namespace.index())["artifacts"][0]
    by_path = namespace.get(row["path"])
    by_id = namespace.get(row["$id"])

    assert by_id == by_path
    assert row["bytes"] == len(by_id.encode("utf-8"))
    assert by_id.endswith("\n")
    assert namespace.get(row["path"].rsplit("/", 1)[-1]) == by_path
    assert json.loads(by_path)["$id"] == row["$id"]


def test_get_rejects_an_unknown_selector() -> None:
    with pytest.raises(KeyError):
        valuations_schema.get("no_such_instrument.schema.json")


def test_validate_preserves_union_context() -> None:
    payload = json.loads(valuations_schema.get("bond.schema.json"))["examples"][0]
    del payload["instrument"]["spec"]["maturity"]
    report = json.loads(valuations_schema.validate("bond.schema.json", json.dumps(payload)))
    assert report["has_errors"]
    assert not report["truncated"]
    assert report["diagnostics"][0]["pointer"] == "/instrument"


def test_validate_resolves_local_references() -> None:
    schema = json.loads(valuations_schema.get("bond.schema.json"))
    assert "Money" in schema["$defs"]
    example = schema["examples"][0]
    assert not json.loads(valuations_schema.validate("bond.schema.json", json.dumps(example)))["has_errors"]


def test_portfolio_spec_schema_checks_what_the_loader_reads() -> None:
    # The spec is a root artifact, so a portfolio document can be checked
    # without loading it; it used to be only a definition of another schema.
    name = "portfolio_spec.schema.json"
    example = json.loads(portfolio_schema.get(name))["examples"][0]
    text = json.dumps(example)

    assert not json.loads(portfolio_schema.validate(name, text))["has_errors"]
    book = Portfolio.from_json(text)
    assert not json.loads(portfolio_schema.validate(name, book.to_json()))["has_errors"]

    # One pass lists every mistake with its place; the loader stops at the first.
    wrong = json.loads(text)
    wrong["valuation_date"] = wrong["as_of"]
    del wrong["base_currency"]
    wrong["positions"][0]["unit"] = "contracts"
    wrong["positions"][0]["instrument_spec"]["spec"]["day_count"] = "ACT/360"
    failures = json.loads(portfolio_schema.validate(name, json.dumps(wrong)))["diagnostics"]

    assert {failure["pointer"] for failure in failures} == {
        "",
        "/positions/0/unit",
        "/positions/0/instrument_spec",
    }
    root_messages = " ".join(failure["message"] for failure in failures if failure["pointer"] == "")
    assert "valuation_date" in root_messages
    assert "base_currency" in root_messages
    with pytest.raises(ValueError, match="invalid Portfolio JSON"):
        Portfolio.from_json(json.dumps(wrong))


def test_instrument_catalogue_is_cheap_to_list() -> None:
    # The point of the index: choosing an instrument must not require loading
    # the umbrella union. Each row is a summary (id, path, title, one-line
    # summary, byte count), never a schema body, so its size does not depend on
    # the schema it describes; the index as a whole grows only by one such row
    # per registered artifact.
    rows = json.loads(valuations_schema.index())["artifacts"]
    umbrella = valuations_schema.get("instrument.schema.json")

    for row in rows:
        assert len(json.dumps(row)) <= 512, row["path"]
    assert len(json.dumps(rows)) * 10 < len(umbrella)


def test_every_registry_crate_publishes_the_same_surface() -> None:
    assert len(NAMESPACES) == 13
    for namespace in NAMESPACES:
        # Namespaces that predate the registry also keep their named accessors,
        # so the trio is a floor rather than the whole surface.
        assert {"get", "index", "validate"} <= set(namespace.__all__)


@pytest.mark.parametrize("namespace", NAMESPACES)
def test_compact_preserves_examples_and_identity(namespace: ModuleType) -> None:
    for row in json.loads(namespace.index())["artifacts"]:
        view = json.loads(namespace.get(row["path"], profile="compact"))
        canonical = json.loads(namespace.get(row["path"]))
        assert view["x-finstack-view"] == "compact-v1"
        assert view["x-finstack-canonical-id"] == row["$id"]
        assert view["examples"] == canonical["examples"]
        assert view.get("required") == canonical.get("required")


def test_compact_preserves_currency_union() -> None:
    view = json.loads(valuations_schema.get("money.schema.json", profile="compact"))
    branches = view["$defs"]["Currency"]["oneOf"]
    assert any(branch.get("const") == "USD" for branch in branches)


def test_get_rejects_an_unknown_profile() -> None:
    with pytest.raises(ValueError, match="unknown schema profile"):
        valuations_schema.get("bond.schema.json", profile="strict")


@pytest.mark.parametrize("namespace", NAMESPACES)
@pytest.mark.parametrize("selector", ["", "json", ".schema.json"])
def test_registry_rejects_partial_selectors(namespace: ModuleType, selector: str) -> None:
    exception = KeyError if selector else ValueError
    with pytest.raises(exception):
        namespace.get(selector)
    with pytest.raises(exception):
        namespace.validate(selector, "{}")


@pytest.mark.parametrize("family", ["rate", "cds", "cds_tranche", "inflation", "vol", "xccy"])
def test_published_calibration_quote_examples(family: str) -> None:
    selector = f"{family}_quote.schema.json"
    examples = json.loads(calibration_schema.get(selector))["examples"]
    assert examples
    for example in examples:
        assert not json.loads(calibration_schema.validate(selector, json.dumps(example)))["has_errors"]
        if family == "cds_tranche":
            assert example["upfront_fraction"] == 0.0425
