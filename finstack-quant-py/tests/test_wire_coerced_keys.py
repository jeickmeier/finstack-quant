"""Every key a binding coerces before serde is accounted for in the generated wire types.

A dict input normally reaches Rust as its wire form, and the generated wire type says exactly that. A few
bindings coerce one key first (`fields_with_decimal_from_py` turns a `Bps`, a `Rate` or a number into the exact
decimal the field stores), so the parameter accepts more than the key's wire type. Each such key is either:

- a keyword of a typed constructor, whose stub annotates that keyword itself, or
- a key of a dict parameter, listed in `wire_coerced_keys.toml` so the generator emits `<Type>Input`.

This test reads the binding sources and fails when a coerced key is in neither list, which is how a wire
type would silently become narrower than the binding it describes.
"""

from __future__ import annotations

from pathlib import Path
import re
import tomllib

REPO = Path(__file__).resolve().parents[2]
BINDINGS = REPO / "finstack-quant-py" / "src" / "bindings"
TABLE = REPO / "finstack-quant-py" / "wire_coerced_keys.toml"
# Typed constructors that take keywords: (Rust type, coerced keyword).
KEYWORD_CONSTRUCTORS = {
    ("FixedLegSpec", "rate"),
    ("FloatLegSpec", "spread_bp"),
    ("PremiumLegSpec", "coupon_bp"),
    ("FloatingRateSpec", "spread_bp"),
}
CALL = re.compile(r"fields_with_decimal_from_py\(\s*(?:[^\"()]|\([^()]*\))*?\"(\w+)\",\s*\"(\w+)\"", re.S)


def _coerced_in_bindings() -> set[tuple[str, str]]:
    found: set[tuple[str, str]] = set()
    for source in sorted(BINDINGS.rglob("*.rs")):
        found.update(CALL.findall(source.read_text(encoding="utf-8")))
    return found


def _listed() -> list[dict]:
    return tomllib.loads(TABLE.read_text(encoding="utf-8"))["coerced"]


def test_every_coerced_key_is_classified() -> None:
    """A binding that coerces a new key must add it to one of the two lists."""
    table = {(entry["type"], entry["key"]) for entry in _listed()}
    assert _coerced_in_bindings() == KEYWORD_CONSTRUCTORS | table


def test_each_table_entry_names_its_binding() -> None:
    """The binding file an entry cites exists and coerces that key of that type."""
    for entry in _listed():
        source = REPO / entry["binding"]
        assert source.is_file(), entry["binding"]
        assert (entry["type"], entry["key"]) in set(CALL.findall(source.read_text(encoding="utf-8")))


def test_each_table_entry_has_its_input_variant() -> None:
    """The generated module exports `<Type>Input` for every entry."""
    for entry in _listed():
        module = REPO / "finstack-quant-py" / "finstack_quant" / "_wire" / f"{entry['module']}.pyi"
        text = module.read_text(encoding="utf-8")
        assert f"class {entry['type']}Input(TypedDict):" in text
        assert f'    "{entry["type"]}Input",' in text
