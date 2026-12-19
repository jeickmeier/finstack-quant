"""Tests for the ledger that records where each test data file comes from."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

import pytest

_SCRIPT_PATH = Path(__file__).parents[1] / "checks" / "check_fixture_origins.py"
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
    """Valid inputs, vendor, regression_pin, cited_formula, and external_generator origins pass cleanly."""
    inp = _write(tmp_path, "crate/tests/data/input.json")
    vend = _write(tmp_path, "crate/tests/data/nested/vendor.CSV")
    pin = _write(tmp_path, "crate/tests/data/pin.json")
    cited = _write(tmp_path, "crate/tests/data/cited.json")
    ext_backed = _write(tmp_path, "crate/tests/data/ext.json")
    _write(tmp_path, "crate/tests/data/support.rs")
    _write(tmp_path, "scripts/golden/academic/formula.py", '"""Formula from Smith (1999)."""\nx = 1 + 2\n')
    _write(tmp_path, "scripts/golden/quantlib/ext.py", "print('ok')\n")
    ledger = {
        "inputs": {"files": [inp]},
        "vendor": {"files": [vend]},
        "regression_pin": {"files": [pin]},
        "cited_formula": {"formula": {"script": "scripts/golden/academic/formula.py", "files": [cited]}},
        "external_generator": {"ext": {"script": "scripts/golden/quantlib/ext.py", "files": [ext_backed]}},
    }

    pairs, scripts = _MODULE.parse_ledger(ledger)

    assert len(pairs) == 5
    assert _MODULE.findings(tmp_path, pairs, external_scripts=scripts) == []


def test_recursive_scan_catches_unlisted_subdirectory_and_case_variants(tmp_path: Path) -> None:
    """Nested subdirectory data files and uppercase suffixes cannot evade covered-dir checks."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/sub/hidden.JSON")
    pairs, scripts = _MODULE.parse_ledger({"inputs": {"files": [listed]}})

    assert _MODULE.findings(tmp_path, pairs, external_scripts=scripts) == [
        "crate/tests/data/sub/hidden.JSON: data file in a ledgered directory has no origin in "
        "scripts/golden/fixtures.toml"
    ]


def test_each_ledger_defect_and_ast_violation_is_reported(tmp_path: Path) -> None:
    """Missing files, duplicates, missing scripts, and impure generators fail cleanly."""
    listed = _write(tmp_path, "crate/tests/data/listed.json")
    _write(tmp_path, "crate/tests/data/new.json")
    _write(
        tmp_path,
        "scripts/golden/quantlib/impure_ext.py",
        "from finstack_quant.core import money\nprint(money)\n",
    )
    _write(
        tmp_path,
        "scripts/golden/academic/bad_formula.py",
        '"""No citation year here."""\nimport finstack_quant\ndef philox_stream():\n    return 0\n',
    )
    impure_ext = _write(tmp_path, "other/fixtures/ext_impure.json")
    bad_formula = _write(tmp_path, "other/fixtures/formula.json")
    pairs = [
        ("inputs", listed),
        ("earlier", listed),
        ("inputs", "crate/tests/data/gone.json"),
        ("external_generator.missing", _write(tmp_path, "other/fixtures/ext.json")),
        ("external_generator.impure", impure_ext),
        ("cited_formula.bad", bad_formula),
    ]

    found = _MODULE.findings(
        tmp_path,
        pairs,
        external_scripts={
            "external_generator.missing": "scripts/golden/nope.py",
            "external_generator.impure": "scripts/golden/quantlib/impure_ext.py",
            "cited_formula.bad": "scripts/golden/academic/bad_formula.py",
        },
    )
    assert found == [
        "crate/tests/data/gone.json: listed under `inputs` but the file does not exist",
        "crate/tests/data/listed.json: listed under both `inputs` and `earlier`",
        "crate/tests/data/new.json: data file in a ledgered directory has no origin in scripts/golden/fixtures.toml",
        "other/fixtures/ext.json: external generator script `scripts/golden/nope.py` for "
        "`external_generator.missing` does not exist",
        "scripts/golden/academic/bad_formula.py: cited_formula docstring must include a bibliographic citation year",
        "scripts/golden/academic/bad_formula.py: cited_formula must not mirror RNG stream `philox_stream`",
        "scripts/golden/academic/bad_formula.py: generator must not import `finstack_quant`",
        "scripts/golden/quantlib/impure_ext.py: generator must not import from `finstack_quant.core`",
    ]


def test_ledger_bans_unverified_retired_generator_unknown_keys_empty_tables_and_bad_paths() -> None:
    """Schema hardening rejects unverified/retired tables, typos, empty lists, and non-canonical paths."""
    with pytest.raises(ValueError, match="`unverified` origin is banned"):
        _MODULE.parse_ledger({"unverified": {"files": ["crate/tests/data/a.json"]}})

    with pytest.raises(ValueError, match="`generator` origin is retired"):
        _MODULE.parse_ledger({"generator": {"calc": {"files": ["crate/tests/data/a.json"]}}})

    with pytest.raises(ValueError, match="Unknown top-level ledger section"):
        _MODULE.parse_ledger({"generators": {"calc": {"files": ["a.json"]}}})

    with pytest.raises(ValueError, match="unknown key"):
        _MODULE.parse_ledger({"inputs": {"file": ["a.json"], "files": ["a.json"]}})

    with pytest.raises(TypeError, match="non-empty list"):
        _MODULE.parse_ledger({"regression_pin": {"files": []}})

    with pytest.raises(ValueError, match="Invalid external_generator name"):
        _MODULE.parse_ledger({
            "external_generator": {"../bad": {"script": "scripts/golden/ext.py", "files": ["a.json"]}}
        })

    with pytest.raises(ValueError, match="not canonical"):
        _MODULE.parse_ledger({"inputs": {"files": ["./crate/tests/data/a.json"]}})


def test_the_repository_ledger_is_consistent() -> None:
    """The checked-in ledger passes against the checked-in tree."""
    assert _MODULE.main() == 0
