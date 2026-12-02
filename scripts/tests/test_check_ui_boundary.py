"""Tests for the one-way dependency guard between the engine and the component registry."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

_SCRIPT_PATH = Path(__file__).parents[1] / "check_ui_boundary.py"
_SPEC = importlib.util.spec_from_file_location("check_ui_boundary", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)

_ZERO_TRACE = "finstack-quant-py/tests/parity/test_zero_trace_invariants.py"


def _write(root: Path, relative: str, text: str) -> str:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return relative


def test_engine_and_binding_files_may_not_name_the_registry_or_the_docs_site(tmp_path: Path) -> None:
    """A path in code, a comment and a Markdown link all fail, in each of the three trees."""
    files = [
        _write(
            tmp_path,
            "finstack-quant/valuations/tests/instruments/wire_keys.rs",
            'fn cases() -> Value {\n    read(&root().join("finstack-quant-ui/tests/cases.json"))\n}\n',
        ),
        _write(tmp_path, "finstack-quant-py/tests/test_pricing.py", "# reads the docs-site gallery data\nx = 1\n"),
        _write(tmp_path, "finstack-quant-wasm/README.md", "See the [registry](../finstack-quant-ui/README.md).\n"),
    ]

    found = _MODULE.findings(tmp_path, files)

    assert [line.split(":", 2)[:2] for line in found] == [
        ["finstack-quant/valuations/tests/instruments/wire_keys.rs", "2"],
        ["finstack-quant-py/tests/test_pricing.py", "1"],
        ["finstack-quant-wasm/README.md", "1"],
    ]
    assert _MODULE.main(tmp_path, files) == 1


def test_the_repository_wide_scan_and_binary_files_are_exempt(tmp_path: Path) -> None:
    """The retired-name scan names both trees by design; a binary file is not text to scan."""
    files = [
        _write(
            tmp_path, _ZERO_TRACE, '_SOURCE_DIRS = ("finstack-quant", "finstack-quant-ui")\nGALLERY = "docs-site"\n'
        ),
        _write(tmp_path, "finstack-quant/core/src/lib.rs", "//! The engine. A UI may render its results.\n"),
        "finstack-quant-wasm/pkg/missing.wasm",
    ]
    binary = tmp_path / "finstack-quant-wasm/tests/fixture.bin"
    binary.parent.mkdir(parents=True, exist_ok=True)
    binary.write_bytes(b"\0finstack-quant-ui\0")
    files.append("finstack-quant-wasm/tests/fixture.bin")

    assert _MODULE.findings(tmp_path, files) == []
    assert _MODULE.main(tmp_path, files) == 0


def test_this_repository_respects_the_boundary() -> None:
    """The tracked engine and binding trees name neither the registry nor the docs site."""
    root = _MODULE.REPO_ROOT

    assert _MODULE.findings(root, _MODULE.tracked_files(root)) == []
