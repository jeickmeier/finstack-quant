"""The Python extension build reuses the Rust test build's compiled crates.

`maturin develop` builds `finstack-quant-py` alone; `rust-test` and `gen-write`
build the rest of the workspace with its dev-dependencies. Cargo compiles a
crate once per distinct feature set of the crate and of everything below it, so
a single feature that only one of the two builds turns on recompiles the stack
from that crate up. The alignment entries in `finstack-quant-py/Cargo.toml` and
`finstack-quant/test-utils/Cargo.toml` keep the two graphs equal for every
package the library crates build on; this test fails when they drift.
"""

from __future__ import annotations

import functools
from pathlib import Path
import re
import shutil
import subprocess

import pytest

ROOT = Path(__file__).resolve().parents[2]
# Members whose own dependencies only one of the two builds compiles.
BINDING_ONLY = ("finstack-quant-py", "finstack-quant-wasm", "finstack-quant-wasm-macros")
EXTENSION_BUILD = ("-p", "finstack-quant-py", "--features", "extension-module", "-e", "normal,build")
TEST_BUILD = ("--workspace", "--exclude", "finstack-quant-py", "-e", "normal,build,dev")


@functools.cache
def _features(*selection: str) -> dict[str, frozenset[str]]:
    """Package (`name version`) -> enabled features for one cargo invocation."""
    cargo = shutil.which("cargo")
    if cargo is None:
        pytest.skip("cargo is not on PATH")
    out = subprocess.run(  # noqa: S603
        [cargo, "tree", "--locked", *selection, "--prefix", "none", "-f", "{p}|{f}"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    features: dict[str, set[str]] = {}
    for line in out.splitlines():
        if not line.strip() or "|" not in line:
            continue
        package, _, enabled = line.replace(" (*)", "").partition("|")
        name = re.sub(r" \(.*\)$", "", package).strip()
        if not name:
            continue
        features.setdefault(name, set()).update(feature for feature in enabled.split(",") if feature)
    return {name: frozenset(enabled) for name, enabled in features.items()}


def _shared_drift(
    current: dict[str, frozenset[str]],
    baseline: dict[str, frozenset[str]],
    packages: set[str] | None = None,
) -> dict[str, tuple[list[str], list[str]]]:
    """Return shared packages whose resolved feature sets differ between two graphs."""
    shared = (set(current) & set(baseline)) if packages is None else (packages & set(current) & set(baseline))
    return {
        package: (sorted(current[package] - baseline[package]), sorted(baseline[package] - current[package]))
        for package in sorted(shared)
        if current[package] != baseline[package]
    }


def test_extension_build_and_test_build_enable_the_same_features() -> None:
    """Every package under the library crates has one feature set in both builds."""
    excludes = [arg for member in BINDING_ONLY for arg in ("--exclude", member)]
    library = _features("--workspace", *excludes, "-e", "normal,build")
    extension = _features(*EXTENSION_BUILD)
    tests = _features(*TEST_BUILD)
    drift = _shared_drift(extension, tests, set(library))
    assert not drift, (
        "features differ between the extension build and the test build "
        f"(package: only in extension, only in tests): {drift}; "
        "add the missing feature to the alignment block of finstack-quant-py/Cargo.toml "
        "or finstack-quant/test-utils/Cargo.toml"
    )


def test_rust_lint_matches_test_build() -> None:
    """`rust-lint` (`--workspace --all-features`) shares feature hashes with `rust-test`."""
    lint = _features("--workspace", "--all-features", "-e", "normal,build,dev")
    tests = _features(*TEST_BUILD)
    drift = _shared_drift(lint, tests)
    assert not drift, f"features differ between rust-lint and rust-test: {drift}"


def test_rust_doctest_matches_test_build() -> None:
    """`rust-test --doctest` shares feature hashes (including `syn@3`) with `rust-test`."""
    doctest = _features(
        "--workspace",
        "--exclude",
        "finstack-quant-py",
        "--exclude",
        "finstack-quant-wasm",
        "-e",
        "normal,build,dev",
    )
    tests = _features(*TEST_BUILD)
    drift = _shared_drift(doctest, tests)
    assert not drift, f"features differ between rust-test --doctest and rust-test: {drift}"


def test_rust_build_and_doc_match_test_build() -> None:
    """`rust-build` and stable `rust-doc` share feature hashes with `rust-test`."""
    build = _features(
        "--workspace",
        "--exclude",
        "finstack-quant-py",
        "--exclude",
        "finstack-quant-wasm",
        "-e",
        "normal,build",
    )
    tests = _features(*TEST_BUILD)
    drift = _shared_drift(build, tests)
    assert not drift, f"features differ between rust-build/rust-doc and rust-test: {drift}"


@pytest.mark.parametrize(
    "package",
    [
        "finstack-quant-core",
        "finstack-quant-models",
        "finstack-quant-valuations",
        "finstack-quant-valuations-exotics",
        "finstack-quant-portfolio",
        "finstack-quant-analytics",
        "finstack-quant-arrow",
        "finstack-quant",
        "finstack-quant-wasm",
    ],
)
def test_scoped_crate_builds_match_test_build(package: str) -> None:
    """Scoped `-p <package>` test/lint builds reuse `rust-test`'s feature graph."""
    scoped = _features("-p", package, "-e", "normal,build,dev")
    tests = _features(*TEST_BUILD)
    drift = _shared_drift(scoped, tests)
    assert not drift, f"features differ between -p {package} and rust-test: {drift}"


def test_wasm32_build_and_test_match() -> None:
    """`wasm-build` and `wasm-test` resolve identical features on `wasm32-unknown-unknown`."""
    wasm_build = _features("-p", "finstack-quant-wasm", "--target", "wasm32-unknown-unknown", "-e", "normal,build")
    wasm_test = _features("-p", "finstack-quant-wasm", "--target", "wasm32-unknown-unknown", "-e", "normal,build,dev")
    drift = _shared_drift(wasm_build, wasm_test)
    assert not drift, f"features differ between wasm-build and wasm-test: {drift}"


@pytest.mark.parametrize(
    "package",
    [
        "finstack-quant-core",
        "finstack-quant-models",
        "finstack-quant-valuations",
        "finstack-quant-portfolio",
        "finstack-quant",
        "finstack-quant-arrow",
    ],
)
def test_no_default_features_excludes_schema_dependencies(package: str) -> None:
    """`--no-default-features` keeps publishable crates free of schema dependencies."""
    minimal = _features("-p", package, "--no-default-features", "-e", "normal,build")
    crate_names = {pkg.split()[0] for pkg in minimal}
    assert "schemars" not in crate_names, f"{package} --no-default-features pulled schemars"
    assert "jsonschema" not in crate_names, f"{package} --no-default-features pulled jsonschema"
