"""Preserve user-defined keys when stripping annotations from the published contracts."""

from pathlib import Path
import runpy

import pytest

wire = runpy.run_path(str(Path(__file__).parents[1] / "codegen" / "generate_python_wire_types.py"))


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
