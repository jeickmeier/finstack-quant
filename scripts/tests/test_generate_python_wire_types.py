"""Preserve Rust type names and property keys in the generated Python wire contracts."""

import ast
import json
from pathlib import Path
import runpy
import tomllib

import pytest

wire = runpy.run_path(str(Path(__file__).parents[1] / "codegen" / "generate_python_wire_types.py"))


def test_econ_record_roots_keep_their_published_fields() -> None:
    """An inline alias must never take a published record name, as BankFit.samples did for Sample."""
    repo = Path(__file__).resolve().parents[2]
    crate = repo / "finstack-quant/econ"
    index = json.loads((crate / "schemas/index.json").read_text())
    host_types = tomllib.loads((repo / wire["HOST_TYPES_FILE"]).read_text())["host_types"]
    stub = ast.parse((repo / wire["OUT_DIR"] / "econ.pyi").read_text())
    records: dict[str, set[str]] = {}
    for node in stub.body:
        match node:
            case ast.ClassDef(name=name, bases=[ast.Name(id="TypedDict")], body=body):
                records[name] = {
                    field.target.id
                    for field in body
                    if isinstance(field, ast.AnnAssign) and isinstance(field.target, ast.Name)
                }
            # Fields such as HpSpec.lambda require the functional form of TypedDict.
            case ast.Assign(
                targets=[ast.Name(id=name)],
                value=ast.Call(func=ast.Name(id="TypedDict"), args=[_, ast.Dict(keys=keys)]),
            ):
                records[name] = {key.value for key in keys if isinstance(key, ast.Constant)}
    for artifact in index["artifacts"]:
        schema = json.loads((crate / artifact["path"]).read_text())
        if "properties" not in schema:
            continue
        name = artifact["type_name"]
        # A host-backed root also accepts the corresponding Python class.
        record = f"{name}Dict" if name in host_types else name
        assert record in records, name
        assert records[record] == set(schema["properties"]), name


def test_annotation_names_are_valid_property_names() -> None:
    """HankShock.default is a loan loss, distinct from the schema's default value."""
    schema = {
        "type": "object",
        "title": "Shock",
        "properties": {
            "default": {"type": "number", "default": 0},
            "title": {"type": "string", "title": "User title"},
            "examples": {"type": "array", "items": {"type": "number"}},
        },
    }
    artifact = {"schema": schema, "type_name": "Shock", "path": "shock", "skipped": False}
    result = wire["bundle"]({"artifacts": [artifact]}, {})
    assert result["$defs"]["Shock"] == {
        "type": "object",
        "properties": {
            "default": {"type": "number"},
            "title": {"type": "string"},
            "examples": {"type": "array", "items": {"type": "number"}},
        },
    }


def test_disagreeing_default_field_shapes_conflict() -> None:
    """Merging same-name contracts must still check the type of the default field."""
    first = {"type": "object", "properties": {"default": {"type": "number"}}}
    second = {"type": "object", "properties": {"default": {"type": "string"}}}
    artifacts = [
        {"schema": first, "type_name": "Shock", "path": "one", "skipped": False},
        {"schema": second, "type_name": "Shock", "path": "two", "skipped": False},
    ]
    with pytest.raises(SystemExit, match="differs between one and two"):
        wire["bundle"]({"name": "econ", "artifacts": artifacts}, {})


def test_wire_key_shadowing_builtin_keeps_its_public_spelling() -> None:
    """Qualify only annotation references in the scope that shadows the type."""
    source = """class Values(TypedDict):
    float: list[float | None]
    other: tuple[float, float]
    label: Literal["float"]

class Weight(TypedDict):
    amount: float
"""
    expected = """class Values(TypedDict):
    float: list[_builtins.float | None]
    other: tuple[_builtins.float, _builtins.float]
    label: Literal["float"]

class Weight(TypedDict):
    amount: float
"""
    assert wire["qualify_builtins"](source) == (expected, True)
