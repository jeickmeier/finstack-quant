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


def _write(root: Path, relative: str, content: str = "{}\n") -> str:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    return relative


def test_a_complete_ledger_with_subdirectories_has_no_findings(tmp_path: Path) -> None:
    """Valid inputs, vendor, generator, and external_generator origins pass cleanly."""
    inp = _write(tmp_path, "crate/tests/data/input.json")
    vend = _write(tmp_path, "crate/tests/data/nested/vendor.CSV")
    backed = _write(tmp_path, "crate/tests/data/backed.json")
    ext_backed = _write(tmp_path, "crate/tests/data/ext.json")
    _write(tmp_path, "crate/tests/data/support.rs")
    _write(tmp_path, "scripts/golden/reference/calc.py", "x = 1 + 2\nprint(x)\n")
    _write(tmp_path, "scripts/golden/ext.py", "print('ok')\n")
    ledger = {
        "inputs": {"files": [inp]},
        "vendor": {"files": [vend]},
        "generator": {"calc": {"files": [backed]}},
        "external_generator": {"ext": {"script": "scripts/golden/ext.py", "files": [ext_backed]}},
    }

    pairs, external_scripts = _MODULE.parse_ledger(ledger)

    assert len(pairs) == 4
    assert _MODULE.findings(tmp_path, pairs, external_scripts=external_scripts) == []


def test_recursive_scan_catches_unlisted_subdirectory_and_case_variants(tmp_path: Path) -> None:
    """Nested subdirectory data files and uppercase suffixes cannot evade covered-dir checks."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/sub/hidden.JSON")
    pairs, external_scripts = _MODULE.parse_ledger({"inputs": {"files": [listed]}})

    assert _MODULE.findings(tmp_path, pairs, external_scripts=external_scripts) == [
        "crate/tests/data/sub/hidden.JSON: data file in a ledgered directory has no origin in "
        "scripts/golden/reference/fixtures.toml"
    ]


def test_each_ledger_defect_and_ast_violation_is_reported(tmp_path: Path) -> None:
    """Missing files, duplicates, missing scripts, and impure generators fail cleanly."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/new.json")
    _write(
        tmp_path,
        "scripts/golden/reference/impure.py",
        "from finstack_quant.core import money\nfrom pathlib import Path\nPath('x').write_text('y')\n",
    )
    impure_fixture = _write(tmp_path, "other/fixtures/values.txt")
    pairs = [
        ("inputs", listed),
        ("earlier", listed),
        ("inputs", "crate/tests/data/gone.json"),
        ("generator.absent", _write(tmp_path, "other/fixtures/absent.txt")),
        ("generator.impure", impure_fixture),
        ("external_generator.missing", _write(tmp_path, "other/fixtures/ext.json")),
    ]

    found = _MODULE.findings(
        tmp_path,
        pairs,
        external_scripts={"external_generator.missing": "scripts/golden/nope.py"},
    )
    assert found == [
        "crate/tests/data/gone.json: listed under `inputs` but the file does not exist",
        "crate/tests/data/listed.json: listed under both `inputs` and `earlier`",
        "crate/tests/data/new.json: data file in a ledgered directory has no origin in "
        "scripts/golden/reference/fixtures.toml",
        "other/fixtures/absent.txt: generator `scripts/golden/reference/absent.py` does not exist",
        "other/fixtures/ext.json: external generator script `scripts/golden/nope.py` for "
        "`external_generator.missing` does not exist",
        "scripts/golden/reference/impure.py: generator must not call `write_text`",
        "scripts/golden/reference/impure.py: generator must not import from `finstack_quant.core`",
    ]


def test_ledger_bans_unverified_unknown_keys_empty_tables_and_bad_paths() -> None:
    """Schema hardening rejects unverified tables, typos, empty lists, and non-canonical paths."""
    with pytest.raises(ValueError, match="`unverified` origin is banned"):
        _MODULE.parse_ledger({"unverified": {"files": ["crate/tests/data/a.json"]}})

    with pytest.raises(ValueError, match="Unknown top-level ledger section"):
        _MODULE.parse_ledger({"generators": {"calc": {"files": ["a.json"]}}})

    with pytest.raises(ValueError, match="unknown key"):
        _MODULE.parse_ledger({"inputs": {"file": ["a.json"], "files": ["a.json"]}})

    with pytest.raises(TypeError, match="non-empty list"):
        _MODULE.parse_ledger({"generator": {"calc": {"files": []}}})

    with pytest.raises(ValueError, match="Invalid generator name"):
        _MODULE.parse_ledger({"generator": {"../bad": {"files": ["a.json"]}}})

    with pytest.raises(ValueError, match="not canonical"):
        _MODULE.parse_ledger({"inputs": {"files": ["./crate/tests/data/a.json"]}})


def test_the_repository_ledger_is_consistent() -> None:
    """The checked-in ledger passes against the checked-in tree."""
    assert _MODULE.main() == 0
