"""Runtime checks for the public JSON Schema namespaces.

These tests pin module topology, the ``__all__`` surface, returned schema text,
and the ``KeyError``/``ValueError`` mapping. Statements use the canonical Rust
schema registry. Returned documents must match the checked-in artifacts, so
stale generated files or extension builds are detected at the host boundary.
"""

from __future__ import annotations

import importlib
import json
from pathlib import Path
from types import ModuleType
from typing import Any

import pytest

from finstack_quant.cashflows import schema as cashflows_schema
from finstack_quant.models.factor import schema as factor_model_schema
from finstack_quant.portfolio import ContractValidationError
from finstack_quant.statements import schema as statements_schema
from finstack_quant.valuations import schema as valuations_schema

REPO_ROOT = Path(__file__).resolve().parents[2]
CASHFLOW_SCHEMA_BASE = "https://finstack_quant.dev/schemas/cashflow/1/"
INSTRUMENT_SCHEMA_BASE = "https://finstack_quant.dev/schemas/instrument/1/"
INSTRUMENT_SCHEMA_DIR = REPO_ROOT / "finstack-quant" / "valuations" / "schemas" / "instruments" / "1"

SCHEMA_MODULES: dict[str, ModuleType] = {
    "finstack_quant.cashflows.schema": cashflows_schema,
    "finstack_quant.models.factor.schema": factor_model_schema,
    "finstack_quant.statements.schema": statements_schema,
    "finstack_quant.valuations.schema": valuations_schema,
}

# (module, selector, repo-relative path of the generated schema artifact).
COMPILED_VS_CHECKED_IN: list[tuple[str, str, str]] = [
    (
        "finstack_quant.statements.schema",
        "financial_model_spec.schema.json",
        "finstack-quant/statements/schemas/statements/1/financial_model_spec.schema.json",
    ),
    (
        "finstack_quant.statements.schema",
        "normalization_config.schema.json",
        "finstack-quant/statements/schemas/statements/1/normalization_config.schema.json",
    ),
    (
        "finstack_quant.statements.schema",
        "statement_result.schema.json",
        "finstack-quant/statements/schemas/statements/1/statement_result.schema.json",
    ),
    (
        "finstack_quant.valuations.schema",
        "instrument.schema.json",
        "finstack-quant/valuations/schemas/instruments/1/instrument.schema.json",
    ),
    (
        "finstack_quant.valuations.schema",
        "valuation_result.schema.json",
        "finstack-quant/valuations/schemas/results/1/valuation_result.schema.json",
    ),
]

# Every schema namespace carries the three registry functions (`get`, `index`,
# `validate`) alongside its own accessors, and lists them in sorted order.
EXPECTED_EXPORTS: dict[str, list[str]] = {
    "finstack_quant.cashflows.schema": [
        "get",
        "index",
        "validate",
    ],
    "finstack_quant.models.factor.schema": [
        "get",
        "index",
        "validate",
    ],
    "finstack_quant.statements.schema": [
        "get",
        "index",
        "validate",
    ],
    "finstack_quant.valuations.schema": [
        "get",
        "index",
        "instrument_types",
        "validate",
    ],
}


def _parse_schema_document(text: str) -> dict[str, Any]:
    """Parse accessor output and assert it is a JSON Schema object."""
    assert isinstance(text, str), f"accessor returned {type(text)!r}, expected str"
    document = json.loads(text)
    assert isinstance(document, dict), "schema text must decode to a JSON object"
    assert "$schema" in document or "title" in document, (
        f"schema object carries neither `$schema` nor `title`: {sorted(document)[:8]}"
    )
    return document


@pytest.mark.parametrize("module_path", sorted(SCHEMA_MODULES))
def test_schema_namespace_is_importable(module_path: str) -> None:
    """Each ``<domain>.schema`` namespace resolves on its public dotted path."""
    imported = importlib.import_module(module_path)
    assert imported is SCHEMA_MODULES[module_path]
    assert imported.__doc__, f"{module_path} must document itself"


@pytest.mark.parametrize("module_path", sorted(SCHEMA_MODULES))
def test_schema_namespace_all_is_exhaustive_and_sorted(module_path: str) -> None:
    """``__all__`` lists every public callable, in sorted order."""
    module = SCHEMA_MODULES[module_path]
    exported = list(module.__all__)
    assert exported == sorted(exported), f"{module_path}.__all__ is not sorted"
    assert exported == EXPECTED_EXPORTS[module_path]

    public = {name for name in dir(module) if not name.startswith("_")}
    assert public == set(exported), (
        f"{module_path}.__all__ diverged from the live surface.\n"
        f"  missing from __all__: {sorted(public - set(exported))}\n"
        f"  listed but absent: {sorted(set(exported) - public)}"
    )
    for name in exported:
        assert callable(getattr(module, name)), f"{module_path}.{name} is not callable"


def test_unknown_instrument_type_raises_key_error() -> None:
    """A missing schema selector and a missing type both raise ``KeyError``."""
    with pytest.raises(KeyError):
        valuations_schema.get("not_a_supported_instrument_type.schema.json")

    with pytest.raises(KeyError, match="not_a_supported_instrument_type"):
        valuations_schema.validate("not_a_supported_instrument_type.schema.json", "{}")


def _bond_example_payload() -> str:
    """Return the worked bond envelope shipped inside the bond schema."""
    document = _parse_schema_document(valuations_schema.get("bond.schema.json"))
    examples = document["examples"]
    assert examples, "bond schema must ship at least one worked example"
    return json.dumps(examples[0])


@pytest.mark.parametrize("selector", ["instrument.schema.json", "bond.schema.json"])
def test_instrument_schema_accepts_a_known_good_envelope(selector: str) -> None:
    """Both selectors validate the published example against the canonical runtime contract.

    Compact descriptions do not participate in validation.
    """
    assert not json.loads(valuations_schema.validate(selector, _bond_example_payload()))["has_errors"]


@pytest.mark.parametrize("selector", ["instrument.schema.json", "bond.schema.json"])
def test_instrument_schema_reports_missing_required_fields(selector: str) -> None:
    payload = json.dumps({"schema": "finstack_quant.instrument/1", "instrument": {"type": "bond", "spec": {}}})
    failures = json.loads(valuations_schema.validate(selector, payload))["diagnostics"]
    assert any(row["pointer"] == "/instrument" and row["phase"] == "structure" for row in failures)


@pytest.mark.parametrize("selector", ["instrument.schema.json", "bond.schema.json"])
def test_instrument_schema_rejects_non_json_text(selector: str) -> None:
    with pytest.raises(ContractValidationError) as raised:
        valuations_schema.validate(selector, "{not json")
    assert raised.value.report
    assert raised.value.report["has_errors"]
    with pytest.raises(ContractValidationError) as duplicate:
        valuations_schema.validate(selector, '{"a/b~": 1, "a/b~": 2}')
    assert duplicate.value.report
    assert duplicate.value.report["diagnostics"][0]["pointer"] == "/a~1b~0"


@pytest.mark.parametrize(
    ("module_path", "selector", "relative_path"),
    COMPILED_VS_CHECKED_IN,
    ids=[selector for _, selector, _ in COMPILED_VS_CHECKED_IN],
)
def test_compiled_schema_matches_checked_in_artifact(
    module_path: str,
    selector: str,
    relative_path: str,
) -> None:
    """The compiled-in copy equals the generated schema file in the repo.

    This is the drift guard behind the "schemas ship with the wheel" promise:
    if a schema is regenerated on disk but the extension is not rebuilt, the
    two documents diverge and this fails.
    """
    artifact = REPO_ROOT / relative_path
    assert artifact.is_file(), f"missing generated schema artifact: {relative_path}"
    module = SCHEMA_MODULES[module_path]
    compiled = _parse_schema_document(module.get(selector))
    assert compiled == json.loads(artifact.read_text(encoding="utf-8"))


def test_cashflow_registry_matches_checked_in_artifacts() -> None:
    """Every indexed cashflow URI resolves to its checked-in artifact."""
    schema_dir = REPO_ROOT / "finstack-quant" / "cashflows" / "schemas" / "cashflow" / "1"
    assert schema_dir.is_dir(), f"missing cashflow schema directory: {schema_dir}"

    ids = [row["$id"] for row in json.loads(cashflows_schema.index())["artifacts"]]
    assert f"{CASHFLOW_SCHEMA_BASE}schedule_params.schema.json" in ids
    for uri in ids:
        assert uri.startswith(CASHFLOW_SCHEMA_BASE), f"unexpected schema URI: {uri!r}"
        document = _parse_schema_document(cashflows_schema.get(uri))
        assert document["$id"] == uri
        artifact = schema_dir / uri.removeprefix(CASHFLOW_SCHEMA_BASE)
        assert artifact.is_file(), f"missing generated schema artifact: {artifact}"
        assert document == json.loads(artifact.read_text(encoding="utf-8"))

    on_disk = {path.name for path in schema_dir.glob("*.schema.json")}
    compiled_in = {uri.removeprefix(CASHFLOW_SCHEMA_BASE) for uri in ids}
    assert compiled_in == on_disk, (
        "cashflow registry diverged from the checked-in schema directory.\n"
        f"  not compiled in: {sorted(on_disk - compiled_in)}\n"
        f"  not on disk: {sorted(compiled_in - on_disk)}"
    )


@pytest.mark.parametrize("instrument_type", sorted(valuations_schema.instrument_types()))
def test_compiled_instrument_type_schema_matches_checked_in_artifact(instrument_type: str) -> None:
    """Every per-type instrument schema matches its checked-in artifact.

    Checking only ``bond`` left the other sixty-nine unguarded: a schema
    regenerated on disk without rebuilding the extension would have gone
    unnoticed for every type but one. The artifact path is derived from the
    schema's own ``$id`` rather than hard-coded, so adding an instrument needs
    no change here.
    """
    compiled = _parse_schema_document(valuations_schema.get(f"{instrument_type}.schema.json"))

    assert compiled.get("title") == instrument_type
    schema_id = compiled.get("$id")
    assert isinstance(schema_id, str), f"{instrument_type} carries no string $id: {schema_id!r}"
    assert schema_id.startswith(INSTRUMENT_SCHEMA_BASE), f"{instrument_type} carries an off-base $id: {schema_id!r}"
    artifact = INSTRUMENT_SCHEMA_DIR / schema_id.removeprefix(INSTRUMENT_SCHEMA_BASE)
    assert artifact.is_file(), f"missing generated schema artifact: {artifact}"
    assert compiled == json.loads(artifact.read_text(encoding="utf-8"))


def test_compiled_instrument_types_cover_the_whole_schema_directory() -> None:
    """The registry and the checked-in schema tree are a bijection.

    This is what stops the parametrized sweep above from silently shrinking: a
    per-type schema that exists on disk but is no longer reachable through
    ``instrument_types()`` (or the reverse) fails here. ``instrument.schema.json``
    is the envelope and has no discriminator of its own.
    """
    types = valuations_schema.instrument_types()
    assert isinstance(types, list)
    assert types, "instrument registry must not be empty"
    assert "bond" in types
    assert len(set(types)) == len(types), "instrument discriminators must be unique"
    ids = {
        instrument_type: json.loads(valuations_schema.get(f"{instrument_type}.schema.json"))["$id"]
        for instrument_type in types
    }
    assert len(set(ids.values())) == len(ids), "two instrument types share one schema $id"

    compiled_in = {schema_id.removeprefix(INSTRUMENT_SCHEMA_BASE) for schema_id in ids.values()}
    on_disk = {
        str(path.relative_to(INSTRUMENT_SCHEMA_DIR)) for path in INSTRUMENT_SCHEMA_DIR.rglob("*.schema.json")
    } - {"instrument.schema.json"}
    assert compiled_in == on_disk, (
        "instrument registry diverged from the checked-in schema directory.\n"
        f"  not compiled in: {sorted(on_disk - compiled_in)}\n"
        f"  not on disk: {sorted(compiled_in - on_disk)}"
    )


# Validator discrimination: payloads that must be REJECTED


def test_type_schema_rejects_another_types_payload() -> None:
    payload = _bond_example_payload()
    assert not json.loads(valuations_schema.validate("bond.schema.json", payload))["has_errors"]
    failures = json.loads(valuations_schema.validate("interest_rate_swap.schema.json", payload))["diagnostics"]
    assert any(row["pointer"] == "/instrument" for row in failures)


@pytest.mark.parametrize("selector", ["instrument.schema.json", "bond.schema.json"])
def test_instrument_schema_rejects_unknown_field(selector: str) -> None:
    payload = json.loads(_bond_example_payload())
    payload["instrument"]["spec"]["not_a_real_field"] = 1
    failures = json.loads(valuations_schema.validate(selector, json.dumps(payload)))["diagnostics"]
    assert any(row["pointer"] == "/instrument" and row["severity"] == "error" for row in failures)


@pytest.mark.parametrize("selector", ["instrument.schema.json", "bond.schema.json"])
def test_instrument_schema_rejects_bad_scalar(selector: str) -> None:
    payload = json.loads(_bond_example_payload())
    payload["instrument"]["spec"]["notional"] = "not-money"
    failures = json.loads(valuations_schema.validate(selector, json.dumps(payload)))["diagnostics"]
    assert any(row["pointer"] == "/instrument" for row in failures)
