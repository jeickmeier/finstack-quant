"""Tests for the ledger that records where each test data file comes from."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

import pytest

_SCRIPT_PATH = Path(__file__).parents[1] / "check_fixture_origins.py"
_SPEC = importlib.util.spec_from_file_location("check_fixture_origins", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)


def _write(root: Path, relative: str) -> str:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("{}\n", encoding="utf-8")
    return relative


def test_a_complete_ledger_has_no_findings(tmp_path: Path) -> None:
    """Listed files that exist, with an existing generator, pass; source files beside them are ignored."""
    backed = _write(tmp_path, "crate/tests/data/backed.json")
    pinned = _write(tmp_path, "crate/tests/data/pinned.csv")
    _write(tmp_path, "crate/tests/data/support.rs")
    _write(tmp_path, "scripts/golden/reference/calc.py")
    ledger = {"generator": {"calc": {"files": [backed]}}, "unverified": {"files": [pinned]}}

    pairs = _MODULE.origins(ledger)

    assert pairs == [("unverified", pinned), ("generator.calc", backed)]
    assert _MODULE.findings(tmp_path, pairs) == []


def test_each_ledger_defect_is_reported(tmp_path: Path) -> None:
    """An unlisted neighbour, a missing file, a double listing and a missing generator each fail."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/new.json")
    pairs = [
        ("unverified", listed),
        ("earlier", listed),
        ("unverified", "crate/tests/data/gone.json"),
        ("generator.absent", _write(tmp_path, "other/fixtures/values.txt")),
    ]

    assert _MODULE.findings(tmp_path, pairs) == [
        "crate/tests/data/gone.json: listed under `unverified` but the file does not exist",
        "crate/tests/data/listed.json: listed under both `unverified` and `earlier`",
        "crate/tests/data/new.json: data file in a ledgered directory has no origin in "
        "scripts/golden/reference/fixtures.toml",
        "other/fixtures/values.txt: generator `scripts/golden/reference/absent.py` does not exist",
    ]


def test_a_malformed_table_is_rejected() -> None:
    """A table without a list of paths is an error, not an empty ledger."""
    with pytest.raises(TypeError, match="`unverified` must be a table"):
        _MODULE.origins({"unverified": {"files": "crate/tests/data/a.json"}})


def test_the_repository_ledger_is_consistent() -> None:
    """The checked-in ledger passes against the checked-in tree."""
    assert _MODULE.main() == 0
