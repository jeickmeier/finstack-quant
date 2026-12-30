"""Cross-host fixtures for the ``*.schema`` namespaces bound to WASM by slice PX1.

Every case is computed here by the Python binding and compared with
``finstack-quant-wasm/tests/facade/schema_parity.json``. The facade test
``finstack-quant-wasm/tests/facade/schema_parity.test.mjs`` computes the same
cases through the WASM binding and asserts the same values, so both hosts are
pinned to one Rust result. Python returns JSON text where WASM returns plain
objects; the cases compare the parsed documents.

The fixture is derived from the published schemas; ``mise run gen-write``
regenerates it separately from both test runners. The instrument payload is the
fixture's JSON text (the WASM serialization of the bond schema example), so both
hosts validate the same bytes.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

import finstack_quant
from finstack_quant import (
    analytics,
    attribution,
    calibration,
    cashflows,
    core,
    covenants,
    econ,
    margin,
    portfolio,
    scenarios,
    statements,
    valuations,
)
from finstack_quant.models import factor

PARITY = Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/schema_parity.json"

# Facade namespace path -> (Python schema module, selector of the artifact exercised).
REGISTRIES: dict[str, tuple[Any, str]] = {
    "analytics": (analytics.schema, "correlation_result.schema.json"),
    "core": (core.schema, "period_plan.schema.json"),
    "attribution": (attribution.schema, "attribution.schema.json"),
    "calibration": (calibration.schema, "calibration.schema.json"),
    "cashflows": (cashflows.schema, "amortization_spec.schema.json"),
    "covenants": (covenants.schema, "covenant_engine.schema.json"),
    "econ": (econ.schema, "linear_fit.schema.json"),
    "margin": (margin.schema, "schemas/margin/1/ead_result.schema.json"),
    "models.factor": (factor.schema, "factor_model_config.schema.json"),
    "portfolio": (portfolio.schema, "cell_config.schema.json"),
    "scenarios": (scenarios.schema, "scenario.schema.json"),
    "statements": (statements.schema, "financial_model_spec.schema.json"),
    "valuations": (valuations.schema, "bond.schema.json"),
    "": (finstack_quant.schema, "https://finstack_quant.dev/schemas/instrument/1/fixed_income/bond.schema.json"),
}
# A payload no published object schema accepts, sent as JSON text by both hosts.
INVALID_PAYLOAD = '{"not_a_field": 1}'


def _summary(text: str) -> dict[str, Any]:
    """Identity of a schema document: enough to tell both hosts read the same one."""
    document = json.loads(text)
    return {
        "id": document.get("$id"),
        "title": document.get("title"),
        "keys": sorted(document),
        "definitions": sorted(document.get("$defs", {})),
    }


def _index(text: str) -> dict[str, Any]:
    """An index without its prose columns: ``bytes`` pins each rendered document's size."""
    index = json.loads(text)
    keep = ("domain", "path", "$id", "type_name", "kind", "bytes")
    return {
        "schema_index_version": index["schema_index_version"],
        "artifacts": [{key: row[key] for key in keep if key in row} for row in index["artifacts"]],
    }


def _cases(instrument_json: str) -> dict[str, Any]:
    registries = {}
    for path, (module, selector) in REGISTRIES.items():
        registries[path] = {
            "selector": selector,
            "index": _index(module.index()),
            "canonical": _summary(module.get(selector)),
            "compact": _summary(module.get(selector, "compact")),
            "report": json.loads(module.validate(selector, INVALID_PAYLOAD)),
        }
    cashflow_ids = [row["$id"] for row in json.loads(cashflows.schema.index())["artifacts"]]
    return {
        "invalid_payload": INVALID_PAYLOAD,
        "registries": registries,
        "domains": finstack_quant.schema.domains(),
        "cashflows_resources": {uri: _summary(cashflows.schema.get(uri)) for uri in cashflow_ids},
        "instrument": {
            "json": instrument_json,
            "envelope": json.loads(valuations.schema.validate("instrument.schema.json", instrument_json)),
            "typed": json.loads(valuations.schema.validate("bond.schema.json", instrument_json)),
        },
    }


def test_python_matches_the_cross_host_fixture() -> None:
    parity = json.loads(PARITY.read_text())
    instrument_json = parity["instrument"]["json"]
    bond = json.loads(valuations.schema.get("bond.schema.json"))["examples"][0]
    assert json.loads(instrument_json) == bond
    actual = _cases(instrument_json)
    for path, case in actual["registries"].items():
        assert case["report"]["has_errors"], f"{path} accepted the invalid payload"
    assert actual == parity


def test_domains_come_from_the_rust_registry() -> None:
    schema = finstack_quant.schema
    rows = json.loads(schema.index())["artifacts"]
    assert schema.domains() == sorted({row["domain"] for row in rows})

    # The factor crate publishes its own domain, apart from the models crate's.
    uris = {(row["domain"], row["path"]): row["$id"] for row in rows}
    for domain, name in (("models", "almgren_chriss_model"), ("factor_model", "position_risk_request")):
        uri = uris[domain, f"schemas/{domain}/1/{name}.schema.json"]
        assert json.loads(schema.get(uri))["$id"] == uri

    selector = "almgren_chriss_model.schema.json"
    params = {"gamma": 0, "eta": 1e-5, "delta": 1}
    assert not json.loads(schema.validate(selector, json.dumps(params)))["has_errors"]
    failures = json.loads(schema.validate(selector, json.dumps({**params, "delta": 0})))["diagnostics"]
    assert [failure["pointer"] for failure in failures] == ["/delta"]


def test_unknown_selector_and_profile_raise_the_mapped_exceptions() -> None:
    with pytest.raises(KeyError, match="no_such_schema"):
        core.schema.get("no_such_schema.json")
    with pytest.raises(ValueError, match="unknown schema profile"):
        core.schema.get("period_plan.schema.json", "nope")
