"""Structural parity checks driven by ``finstack-quant-py/parity_contract.toml``."""

from __future__ import annotations

import ast
from collections import Counter
import importlib
import inspect
from pathlib import Path
import re
import tomllib
from types import ModuleType
from typing import Any

import pytest
from tests.stub_helpers import parse_stub

from finstack_quant import finstack_quant as extension

CONTRACT_PATH = Path(__file__).parents[2] / "parity_contract.toml"
ROOT = CONTRACT_PATH.parents[1]
VALID_MODULE_STATUSES = {"exists", "flattened", "missing"}


def _load_contract() -> dict[str, Any]:
    return tomllib.loads(CONTRACT_PATH.read_text())


CONTRACT = _load_contract()


def _module_entries(*statuses: str) -> list[tuple[str, str, str, str]]:
    entries: list[tuple[str, str, str, str]] = []
    for crate_name, crate in CONTRACT["crates"].items():
        for module_name, spec in crate.get("modules", {}).items():
            status = spec["status"]
            if status in statuses:
                entries.append((crate_name, module_name, spec["python"], status))
    return entries


PUBLIC_MODULES = _module_entries("exists", "flattened")
MISSING_MODULES = _module_entries("missing")


def _check_keys(path: str, value: Any, *, required: str = "", optional: str = "") -> None:
    assert isinstance(value, dict), f"{path} must be a table"
    expected = set(required.split())
    unknown = set(value) - expected - set(optional.split())
    missing = expected - set(value)
    assert not unknown, f"{path} has unknown keys {sorted(unknown)}"
    assert not missing, f"{path} is missing keys {sorted(missing)}"


def _check_text(path: str, value: Any) -> None:
    assert isinstance(value, str), f"{path} must be a string"
    assert value.strip(), f"{path} must be nonempty"


def _check_text_map(path: str, value: Any) -> None:
    assert isinstance(value, dict), f"{path} must be a table"
    assert value, f"{path} must be nonempty"
    for key, item in value.items():
        _check_text(f"{path}.{key}", item)


def _check_names(path: str, value: Any) -> None:
    assert isinstance(value, list), f"{path} must be a list"
    for name in value:
        _check_text(path, name)


def _check_rust_library(root: str, crate_name: str, rust_lib: str) -> None:
    _check_text(f"{root}.rust_crate", crate_name)
    _check_text(f"{root}.rust_lib", rust_lib)
    source = ROOT / rust_lib
    assert source.name == "lib.rs", f"{root} must name a Rust library"
    assert source.is_file(), f"{root} points to a missing Rust library: {source}"
    manifest = tomllib.loads((source.parents[1] / "Cargo.toml").read_text())
    assert manifest["package"]["name"] == crate_name


def _check_crate_rows() -> None:
    pinned_modules: set[str] = set()
    for alias, spec in CONTRACT["crates"].items():
        path = f"crates.{alias}"
        _check_keys(
            path, spec, required="python_package public", optional="rust_crate rust_lib note modules module_symbols"
        )
        package = spec["python_package"]
        assert package == f"finstack_quant.{alias}", f"{path} must name its canonical Python namespace"
        _check_names(f"{path}.public", spec["public"])
        if alias == "reporting":
            assert {"rust_crate", "rust_lib"}.isdisjoint(spec)
        else:
            _check_rust_library(path, spec["rust_crate"], spec["rust_lib"])
        if "note" in spec:
            _check_text(f"{path}.note", spec["note"])
        for name, row in spec.get("modules", {}).items():
            prefix = f"{path}.modules.{name}"
            _check_keys(prefix, row, required="python status", optional="note")
            assert row["status"] in VALID_MODULE_STATUSES, f"{prefix} has unknown status {row['status']!r}"
            _check_text(f"{prefix}.python", row["python"])
            if "note" in row:
                _check_text(f"{prefix}.note", row["note"])
        for name, row in spec.get("module_symbols", {}).items():
            module = f"{package}.{name}"
            assert module not in pinned_modules, f"{module} has more than one symbol table"
            pinned_modules.add(module)
            prefix = f"{path}.module_symbols.{name}"
            _check_keys(prefix, row, required="public", optional="note")
            _check_names(f"{prefix}.public", row["public"])
            if "note" in row:
                _check_text(f"{prefix}.note", row["note"])


def _check_ledger_rows() -> None:
    parity = CONTRACT["parity"]
    _check_keys(
        "parity",
        parity,
        required="exclusion_reasons python_rule_excluded_members js_rule_members rust_names modules members js",
    )
    _check_names("parity.exclusion_reasons", parity["exclusion_reasons"])
    for key in ("python_rule_excluded_members", "js_rule_members", "rust_names"):
        _check_text_map(f"parity.{key}", parity[key])
    assert set(parity["python_rule_excluded_members"].values()) <= set(parity["exclusion_reasons"])
    for group, keys in (
        ("modules", "js constants_on constructors literal_constructors types renames excluded"),
        ("members", "renames excluded wasm_only"),
        ("js", "wasm_only"),
    ):
        assert isinstance(parity[group], dict)
        assert parity[group]
        for name, entry in parity[group].items():
            prefix = f"parity.{group}.{name}"
            _check_keys(prefix, entry, optional=keys)
            assert entry, f"{prefix} must describe a mapping"
            for key, value in entry.items():
                path = f"{prefix}.{key}"
                if key in {"js", "constants_on"}:
                    _check_text(path, value)
                elif key == "renames":
                    assert isinstance(value, dict), f"{path} must be a table"
                    assert value, f"{path} must be nonempty"
                    for source, rename in value.items():
                        _check_keys(f"{path}.{source}", rename, required="js reason")
                        _check_text_map(f"{path}.{source}", rename)
                else:
                    _check_text_map(path, value)


def test_contract_has_no_unrecognized_fields() -> None:
    """Reject unvalidated keys in crate, symbol and parity-ledger tables."""
    _check_keys("contract", CONTRACT, required="meta crates pyi_top_level parity")
    meta = CONTRACT["meta"]
    _check_keys("meta", meta, required="version description umbrella_crate umbrella_lib")
    assert re.fullmatch(r"\d+\.\d+\.\d+", meta["version"])
    _check_text("meta.description", meta["description"])
    _check_rust_library("meta", meta["umbrella_crate"], meta["umbrella_lib"])
    _check_keys("pyi_top_level", CONTRACT["pyi_top_level"], required="file names")
    _check_text("pyi_top_level.file", CONTRACT["pyi_top_level"]["file"])
    _check_names("pyi_top_level.names", CONTRACT["pyi_top_level"]["names"])
    _check_crate_rows()
    _check_ledger_rows()


def _duplicate_string_lists(value: Any, path: str = "") -> list[tuple[str, list[str]]]:
    duplicates: list[tuple[str, list[str]]] = []
    if isinstance(value, dict):
        for key, child in value.items():
            child_path = f"{path}.{key}" if path else key
            duplicates.extend(_duplicate_string_lists(child, child_path))
    elif isinstance(value, list):
        if all(isinstance(item, str) for item in value):
            counts = Counter(value)
            repeated = sorted(item for item, count in counts.items() if count > 1)
            if repeated:
                duplicates.append((path, repeated))
        else:
            for index, child in enumerate(value):
                duplicates.extend(_duplicate_string_lists(child, f"{path}[{index}]"))
    return duplicates


def test_contract_string_lists_have_unique_entries() -> None:
    """Every string inventory should name each contracted entry exactly once."""
    assert _duplicate_string_lists(CONTRACT) == []


def _umbrella_reexports() -> list[tuple[str, str]]:
    """Return ``(alias, rust_crate)`` pairs from the canonical umbrella crate.

    A top-level ``pub use finstack_quant_x as alias;`` maps ``alias``. A
    ``pub mod alias { pub use finstack_quant_x::*; pub use finstack_quant_y as sub; }``
    block maps ``alias`` to ``finstack_quant_x`` and ``alias.sub`` to
    ``finstack_quant_y`` (the umbrella mounts ``finstack-quant-factor`` at
    ``models::factor`` this way).
    """
    umbrella_path = ROOT / CONTRACT["meta"]["umbrella_lib"]
    source = umbrella_path.read_text()
    pairs = [
        (match.group("alias"), match.group("crate"))
        for match in re.finditer(
            r"^pub\s+use\s+(?P<crate>finstack_quant_[A-Za-z0-9_]+)"
            r"\s+as\s+(?P<alias>[A-Za-z_][A-Za-z0-9_]*)\s*;",
            source,
            re.MULTILINE,
        )
    ]
    for block in re.finditer(
        r"^pub\s+mod\s+(?P<alias>[A-Za-z_][A-Za-z0-9_]*)\s*\{(?P<body>[^}]*)\}",
        source,
        re.MULTILINE,
    ):
        alias = block.group("alias")
        body = block.group("body")
        pairs.extend(
            (alias, match.group("crate"))
            for match in re.finditer(r"pub\s+use\s+(?P<crate>finstack_quant_[A-Za-z0-9_]+)::\*\s*;", body)
        )
        pairs.extend(
            (f"{alias}.{match.group('sub')}", match.group("crate"))
            for match in re.finditer(
                r"pub\s+use\s+(?P<crate>finstack_quant_[A-Za-z0-9_]+)"
                r"\s+as\s+(?P<sub>[A-Za-z_][A-Za-z0-9_]*)\s*;",
                body,
            )
        )
    return pairs


def _contract_umbrella_reexports() -> dict[str, str]:
    """Return the contract's umbrella alias-to-crate mapping."""
    return {
        alias: spec["rust_crate"].replace("-", "_")
        for alias, spec in CONTRACT["crates"].items()
        if "rust_crate" in spec
    }


def test_rust_umbrella_reexports_match_contract() -> None:
    """Rust umbrella aliases and public parity-contract crates must agree exactly."""
    parsed = _umbrella_reexports()
    expected = _contract_umbrella_reexports()

    alias_counts = Counter(alias for alias, _ in parsed)
    crate_counts = Counter(rust_crate for _, rust_crate in parsed)
    duplicate_aliases = sorted(alias for alias, count in alias_counts.items() if count > 1)
    duplicate_crates = sorted(rust_crate for rust_crate, count in crate_counts.items() if count > 1)
    expected_crate_counts = Counter(expected.values())
    duplicate_contract_crates = sorted(rust_crate for rust_crate, count in expected_crate_counts.items() if count > 1)

    actual = dict(parsed)
    missing = sorted(expected.keys() - actual.keys())
    extra = sorted(actual.keys() - expected.keys())
    mismapped = {
        alias: {"expected": expected[alias], "actual": actual[alias]}
        for alias in sorted(expected.keys() & actual.keys())
        if expected[alias] != actual[alias]
    }

    assert not any((duplicate_aliases, duplicate_crates, duplicate_contract_crates, missing, extra, mismapped)), (
        "Rust umbrella re-exports diverged from the parity contract.\n"
        f"  duplicate aliases: {duplicate_aliases}\n"
        f"  duplicate umbrella crates: {duplicate_crates}\n"
        f"  duplicate contract crates: {duplicate_contract_crates}\n"
        f"  missing aliases: {missing}\n"
        f"  extra aliases: {extra}\n"
        f"  mismapped aliases: {mismapped}"
    )


def test_contract_public_modules_are_importable() -> None:
    """Validate every contract row, then import each distinct public path once."""
    paths: set[str] = set()
    for crate_name, module_name, module_path, status in PUBLIC_MODULES:
        assert crate_name
        assert module_name
        assert status in {"exists", "flattened"}
        assert module_path.startswith("finstack_quant."), module_path
        paths.add(module_path)
    assert paths
    for module_path in sorted(paths):
        importlib.import_module(module_path)


@pytest.mark.parametrize(
    ("crate_name", "module_name", "module_path", "status"),
    MISSING_MODULES,
)
def test_contract_missing_modules_are_not_importable(
    crate_name: str,
    module_name: str,
    module_path: str,
    status: str,
) -> None:
    """``missing`` contract entries should stay absent until the contract changes."""
    assert crate_name
    assert module_name
    assert status == "missing"
    with pytest.raises(ModuleNotFoundError) as exc_info:
        importlib.import_module(module_path)

    missing_name = exc_info.value.name
    assert missing_name is not None
    assert module_path == missing_name or module_path.startswith(f"{missing_name}.")


def _pyi_top_level_names(pyi_path: Path) -> set[str]:
    """Extract module-level public names declared in a .pyi stub.

    The regex matches lines starting with a lowercase letter, which by
    convention excludes dunders like ``__all__`` and any underscore-prefixed
    private names without needing a separate filter.
    """
    source = pyi_path.read_text()
    return {m.group(1) for m in re.finditer(r"^([a-z][a-zA-Z0-9_]*)\s*:\s*\w", source, re.MULTILINE)}


def _pyi_all_names(pyi_path: Path) -> list[str]:
    """Extract the string names from a stub's explicit ``__all__`` list."""
    tree = parse_stub(pyi_path.resolve())
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == "__all__" for target in node.targets
        ):
            names = ast.literal_eval(node.value)
            assert isinstance(names, list)
            assert all(isinstance(name, str) for name in names)
            return names
    raise AssertionError(f"{pyi_path} must declare an explicit __all__ list")


def test_pyi_top_level_matches_contract() -> None:
    """The native `.pyi`, extension ``__all__``, and contract must agree.

    Drift in any of the three is a maintenance hazard, since they all encode
    the compiled extension's registered domain modules. Pure-Python packages
    such as ``finstack_quant.reporting`` are tracked separately by the crate
    package and symbol contract entries.
    """
    block = CONTRACT["pyi_top_level"]
    pyi_path = CONTRACT_PATH.parent / block["file"]
    contract = set(block["names"])
    pyi = _pyi_top_level_names(pyi_path)
    extension_all = set(extension.__all__)

    assert pyi == contract, (
        f"finstack_quant.pyi top-level names diverged from contract.\n"
        f"  missing from .pyi: {sorted(contract - pyi)}\n"
        f"  unlisted in contract: {sorted(pyi - contract)}"
    )
    assert extension_all == contract, (
        f"finstack_quant.finstack_quant.__all__ diverged from contract.\n"
        f"  missing from extension __all__: {sorted(contract - extension_all)}\n"
        f"  unlisted in contract: {sorted(extension_all - contract)}"
    )


@pytest.mark.parametrize(("alias", "crate"), CONTRACT["crates"].items(), ids=CONTRACT["crates"])
def test_crate_packages_match_contract(alias: str, crate: dict[str, Any]) -> None:
    """Check crate namespace exports against its pinned Rust-facing inventory."""
    package = crate["python_package"]
    module = importlib.import_module(package)
    expected_symbols = set(crate["public"])
    expected_modules = {
        spec["python"].rsplit(".", 1)[-1]
        for spec in crate.get("modules", {}).values()
        if spec["status"] == "exists" and spec["python"].rpartition(".")[0] == package
    }
    exports = set(module.__all__)
    public_symbols = {
        name for name in dir(module) if not name.startswith("_") and not inspect.ismodule(getattr(module, name))
    }
    assert exports == expected_symbols | expected_modules, (
        f"{alias} runtime exports differ: {sorted(exports ^ (expected_symbols | expected_modules))}"
    )
    assert public_symbols == expected_symbols, (
        f"{alias} public symbols differ: {sorted(public_symbols ^ expected_symbols)}"
    )


MODULE_SYMBOLS = {
    f"{crate['python_package']}.{suffix}": spec["public"]
    for crate in CONTRACT["crates"].values()
    for suffix, spec in crate.get("module_symbols", {}).items()
}


@pytest.mark.parametrize(("path", "expected"), MODULE_SYMBOLS.items(), ids=MODULE_SYMBOLS)
def test_module_symbols_match_contract(path: str, expected: list[str]) -> None:
    """Check every module symbol pin, including nested module paths."""
    module = importlib.import_module(path)
    actual = set(module.__all__)
    assert actual == set(expected), f"{path} public exports differ: {sorted(actual ^ set(expected))}"
    assert all(hasattr(module, name) for name in expected)


def _native_module_paths() -> list[str]:
    """Discover compiled public modules from their registered export names."""
    paths: set[str] = set()

    def visit(module: ModuleType) -> None:
        if module.__name__ in paths:
            return
        paths.add(module.__name__)
        for name in module.__all__:
            value = getattr(module, name)
            if isinstance(value, ModuleType):
                visit(value)

    for domain in extension.__all__:
        visit(getattr(extension, domain))
    return sorted(paths)


@pytest.mark.parametrize("path", _native_module_paths())
def test_compiled_module_exports_match_stub(path: str) -> None:
    """Every compiled module declares the same explicit names in Python and in its stub."""
    module = importlib.import_module(path)
    stub = _module_stub_path(path)
    assert stub is not None, f"{path} has no public stub"
    stub_names = _pyi_all_names(stub)
    runtime_names = module.__all__
    assert len(stub_names) == len(set(stub_names)), f"{stub} repeats names in __all__"
    assert len(runtime_names) == len(set(runtime_names)), f"{path} repeats names in __all__"
    assert set(stub_names) == set(runtime_names), (
        f"{stub} and {path}.__all__ differ: {sorted(set(stub_names) ^ set(runtime_names))}"
    )
    assert all(hasattr(module, name) for name in runtime_names)


def _module_stub_path(python_package: str) -> Path | None:
    """Return the `.pyi` stub that declares ``python_package``, if one exists."""
    parts = python_package.split(".")[1:]
    base = CONTRACT_PATH.parent / "finstack_quant" / Path(*parts)
    for candidate in (base / "__init__.pyi", base.with_suffix(".pyi")):
        if candidate.is_file():
            return candidate
    return None


def test_core_module_rows_match_rust_pub_mods() -> None:
    """Every Rust ``pub mod`` of finstack-quant-core has exactly one ``modules`` row."""
    crate = CONTRACT["crates"]["core"]
    lib = (ROOT / crate["rust_lib"]).read_text()
    rust_mods = set(re.findall(r"^pub mod (\w+);", lib, re.MULTILINE))
    rows = set(crate["modules"])
    assert rows == rust_mods, (
        "core modules rows diverged from Rust `pub mod` declarations.\n"
        f"  missing rows: {sorted(rust_mods - rows)}\n"
        f"  stale rows: {sorted(rows - rust_mods)}"
    )


def _declared_rust_modules(source: str) -> set[str]:
    return set(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*(?:;|\{)", source, re.MULTILINE))


def _pub_rust_modules(source: str) -> set[str]:
    return set(re.findall(r"^pub\s+mod\s+(\w+)\s*(?:;|\{)", source, re.MULTILINE))


RUST_CONTRACT_CRATES = sorted(alias for alias, spec in CONTRACT["crates"].items() if "rust_lib" in spec)


@pytest.mark.parametrize("crate_name", RUST_CONTRACT_CRATES)
def test_contract_module_rows_have_native_owners(crate_name: str) -> None:
    """Every host module row refers to a current Rust module and every Rust ``pub mod`` is tracked."""
    crate = CONTRACT["crates"][crate_name]
    lib = ROOT / crate["rust_lib"]
    source = lib.read_text()
    native = _declared_rust_modules(source)
    pub_mods = _pub_rust_modules(source)
    if crate_name == "valuations":
        core_lib = lib.parents[1] / "core/src/lib.rs"
        for reexports in re.findall(r"^pub use finstack_quant_valuations_core::\{([^}]+)\};", source, re.MULTILINE):
            native.update(_declared_rust_modules(core_lib.read_text()) & set(re.findall(r"\w+", reexports)))
        instruments = lib.parent / "instruments/mod.rs"
        native.update({"composite"} & _declared_rust_modules(instruments.read_text()))
    for alias, _ in _umbrella_reexports():
        parent, sep, sub = alias.partition(".")
        if sep and parent == crate_name:
            native.add(sub)
    rows = set(crate.get("modules", {}))
    dead = sorted(rows - native)
    missing_pub = sorted(pub_mods - rows)
    assert not dead, f"{crate_name} has dead module rows: {dead}"
    assert not missing_pub, f"{crate_name} is missing rows for Rust `pub mod`s: {missing_pub}"


def test_python_curve_phase4_members_are_live() -> None:
    """Python mirrors the canonical Rust Phase 4 curve metadata."""
    module = importlib.import_module("finstack_quant.core.market_data")
    for class_name, members in {
        "DiscountCurve": ["forward"],
        "ForwardCurve": ["rate_between", "index_tenor", "factors"],
    }.items():
        cls = getattr(module, class_name)
        for member in members:
            assert hasattr(cls, member), f"{class_name} missing {member}"


def test_dtsm_removed_from_core_market_data() -> None:
    """DTSM must have one canonical host path under models."""
    core_market_data = importlib.import_module("finstack_quant.core.market_data")
    assert not hasattr(core_market_data, "dtsm")
    with pytest.raises(ModuleNotFoundError):
        importlib.import_module("finstack_quant.core.market_data.dtsm")


def test_volatility_models_have_one_canonical_host_namespace() -> None:
    """Computational volatility APIs must live only under models.volatility."""
    models = importlib.import_module("finstack_quant.models")
    volatility = importlib.import_module("finstack_quant.models.volatility")
    core_market_data = importlib.import_module("finstack_quant.core.market_data")

    for name in ("SabrParameters", "SabrSmile", "SabrCalibrator"):
        assert hasattr(volatility, name)
        assert not hasattr(models, name)
    for artifact_name, removed_methods in {
        "VolSurface": ("value_checked", "value_clamped"),
        "VolCube": ("vol", "vol_clamped", "vol_normal", "vol_normal_clamped"),
        "FxDeltaVolSurface": ("implied_vol", "pillar_vols", "to_vol_surface"),
    }.items():
        artifact = getattr(core_market_data, artifact_name)
        assert not [name for name in removed_methods if hasattr(artifact, name)]
    assert not hasattr(core_market_data, "arbitrage")
    with pytest.raises(ModuleNotFoundError):
        importlib.import_module("finstack_quant.core.market_data.arbitrage")
